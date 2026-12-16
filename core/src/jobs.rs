//! Background work with progress, cancellation and retry. The UI only ever reads snapshots.
use crate::error::{Error, Result};
use crate::logging;
use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use uuid::Uuid;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Clone, Default)]
pub struct Cancel(Arc<AtomicBool>);
impl Cancel {
    pub fn cancel(&self) { self.0.store(true, Ordering::SeqCst) }
    pub fn is_cancelled(&self) -> bool { self.0.load(Ordering::SeqCst) }
    pub fn check(&self) -> Result<()> { if self.is_cancelled() { Err(Error::Cancelled) } else { Ok(()) } }
    /// Sleep that wakes early when cancelled.
    pub fn sleep(&self, d: Duration) -> Result<()> {
        let end = Instant::now() + d;
        while Instant::now() < end {
            self.check()?;
            std::thread::sleep(Duration::from_millis(50).min(end.saturating_duration_since(Instant::now())));
        }
        self.check()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum JobKind { Install, Launch, Content, Java, Account, Profile, Update }

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum JobStatus { Running, Done, Failed(Error), Cancelled }

#[derive(Clone, Debug)]
pub struct JobView {
    pub id: u64,
    pub title: String,
    pub kind: JobKind,
    pub profile: Option<Uuid>,
    pub status: JobStatus,
    pub cancelling: bool,
    pub stage: String,
    pub bytes: (u64, u64),
    pub items: (u64, u64),
    /// Bytes per second over the last few seconds; `None` until there is enough data to be meaningful.
    pub speed: Option<u64>,
    pub can_retry: bool,
    /// Jobs that install several things: how each of them is doing.
    pub parts: Vec<(String, Part)>,
}
/// Where one item of a batch stands. Nothing is in the profile before `Installed`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Part { Waiting, Busy, Ready, Installed, Failed(String) }
impl JobView {
    pub fn fraction(&self) -> Option<f32> {
        match (self.bytes, self.items) {
            ((d, t), _) if t > 0 => Some((d as f64 / t as f64).min(1.0) as f32),
            (_, (d, t)) if t > 0 => Some((d as f64 / t as f64).min(1.0) as f32),
            _ => None,
        }
    }
    pub fn running(&self) -> bool { self.status == JobStatus::Running }
}

#[derive(Default)]
struct Progress {
    stage: String,
    samples: VecDeque<(Instant, u64)>,
    parts: Vec<(String, Part)>,
}

/// Handed to each job; safe to share between worker threads.
pub struct JobCtx {
    pub cancel: Cancel,
    progress: Mutex<Progress>,
    bytes: AtomicU64,
    bytes_total: AtomicU64,
    items: AtomicU64,
    items_total: AtomicU64,
}
impl Default for JobCtx {
    fn default() -> Self {
        JobCtx { cancel: Cancel::default(), progress: Mutex::default(), bytes: 0.into(), bytes_total: 0.into(), items: 0.into(), items_total: 0.into() }
    }
}
impl JobCtx {
    /// Progress nobody looks at, but cancelled together with its parent.
    pub fn with_cancel(c: &Cancel) -> Self { JobCtx { cancel: c.clone(), ..Default::default() } }
    pub fn check(&self) -> Result<()> { self.cancel.check() }
    /// Start a new stage; totals of zero mean the amount of work is unknown.
    pub fn stage(&self, name: impl Into<String>, bytes_total: u64, items_total: u64) {
        let mut p = lock(&self.progress);
        p.stage = name.into();
        p.samples.clear();
        self.bytes.store(0, Ordering::Relaxed);
        self.items.store(0, Ordering::Relaxed);
        self.bytes_total.store(bytes_total, Ordering::Relaxed);
        self.items_total.store(items_total, Ordering::Relaxed);
    }
    pub fn parts(&self, names: impl Iterator<Item = String>) { lock(&self.progress).parts = names.map(|n| (n, Part::Waiting)).collect(); }
    pub fn part(&self, n: usize, p: Part) { if let Some(x) = lock(&self.progress).parts.get_mut(n) { x.1 = p; } }
    pub fn add_bytes(&self, n: u64) { self.bytes.fetch_add(n, Ordering::Relaxed); }
    pub fn sub_bytes(&self, n: u64) { self.bytes.fetch_sub(n, Ordering::Relaxed); }
    pub fn add_item(&self) { self.items.fetch_add(1, Ordering::Relaxed); }

    fn speed(&self) -> Option<u64> {
        let now = Instant::now();
        let b = self.bytes.load(Ordering::Relaxed);
        let mut p = lock(&self.progress);
        if p.samples.back().is_none_or(|(t, _)| now - *t > Duration::from_millis(250)) {
            p.samples.push_back((now, b));
        }
        while p.samples.front().is_some_and(|(t, _)| now - *t > Duration::from_secs(4)) {
            p.samples.pop_front();
        }
        let (t0, b0) = *p.samples.front()?;
        let dt = now - t0;
        (dt > Duration::from_secs(1) && b > b0).then(|| ((b - b0) as f64 / dt.as_secs_f64()) as u64)
    }
}

type Work = Arc<dyn Fn(&JobCtx) -> Result<()> + Send + Sync>;

struct Job {
    id: u64,
    title: String,
    kind: JobKind,
    profile: Option<Uuid>,
    ctx: Arc<JobCtx>,
    status: Mutex<JobStatus>,
    work: Work,
    retryable: bool,
}

/// Owns all jobs. `wake` asks the UI to repaint when something finishes.
#[derive(Clone)]
pub struct Jobs {
    list: Arc<Mutex<Vec<Arc<Job>>>>,
    next: Arc<AtomicU64>,
    wake: Arc<Mutex<Arc<dyn Fn() + Send + Sync>>>,
}
impl Default for Jobs {
    fn default() -> Self {
        Jobs { list: Arc::default(), next: Arc::new(1.into()), wake: Arc::new(Mutex::new(Arc::new(|| {}))) }
    }
}

impl Jobs {
    pub fn set_wake(&self, f: impl Fn() + Send + Sync + 'static) { *lock(&self.wake) = Arc::new(f); }
    pub fn wake(&self) { let w = lock(&self.wake).clone(); w() }

    pub fn spawn(&self, kind: JobKind, profile: Option<Uuid>, title: impl Into<String>, retryable: bool, work: impl Fn(&JobCtx) -> Result<()> + Send + Sync + 'static) -> u64 {
        self.start(kind, profile, title.into(), retryable, Arc::new(work))
    }

    fn start(&self, kind: JobKind, profile: Option<Uuid>, title: String, retryable: bool, work: Work) -> u64 {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let job = Arc::new(Job { id, title, kind, profile, ctx: Arc::default(), status: Mutex::new(JobStatus::Running), work, retryable });
        {
            let mut l = lock(&self.list);
            l.push(job.clone());
            // Keep history short; never drop something that is still running.
            while l.len() > 60 {
                match l.iter().position(|j| *lock(&j.status) != JobStatus::Running) {
                    Some(i) => { l.remove(i); }
                    None => break,
                }
            }
        }
        let this = self.clone();
        std::thread::spawn(move || {
            let res = catch_unwind(AssertUnwindSafe(|| (job.work)(&job.ctx))).unwrap_or_else(|_| Err(Error::Invalid("NorthstarClient hit an internal problem while doing this. Details are in the launcher log.".into())));
            let status = match res {
                Ok(()) => JobStatus::Done,
                Err(Error::Cancelled) => JobStatus::Cancelled,
                Err(e) => {
                    logging::error(format!("{}: {e}", job.title));
                    JobStatus::Failed(e)
                }
            };
            *lock(&job.status) = status;
            this.wake();
        });
        id
    }
    pub fn cancel(&self, id: u64) {
        if let Some(j) = lock(&self.list).iter().find(|j| j.id == id) { j.ctx.cancel.cancel() }
    }
    pub fn cancel_all(&self) { for j in lock(&self.list).iter() { j.ctx.cancel.cancel() } }
    pub fn retry(&self, id: u64) {
        let job = {
            let mut l = lock(&self.list);
            match l.iter().position(|j| j.id == id && j.retryable && *lock(&j.status) != JobStatus::Running) {
                Some(i) => l.remove(i),
                None => return,
            }
        };
        self.start(job.kind, job.profile, job.title.clone(), true, job.work.clone());
    }
    pub fn clear_finished(&self) { lock(&self.list).retain(|j| *lock(&j.status) == JobStatus::Running) }
    pub fn snapshot(&self) -> Vec<JobView> {
        lock(&self.list).iter().rev().map(|j| {
            let status = lock(&j.status).clone();
            let c = &j.ctx;
            // Taken before speed(), which needs the same lock.
            let (stage, parts) = { let p = lock(&c.progress); (p.stage.clone(), p.parts.clone()) };
            let speed = if status == JobStatus::Running { c.speed() } else { None };
            JobView {
                id: j.id, title: j.title.clone(), kind: j.kind, profile: j.profile,
                cancelling: status == JobStatus::Running && c.cancel.is_cancelled(),
                stage,
                parts,
                bytes: (c.bytes.load(Ordering::Relaxed), c.bytes_total.load(Ordering::Relaxed)),
                items: (c.items.load(Ordering::Relaxed), c.items_total.load(Ordering::Relaxed)),
                speed,
                can_retry: j.retryable && matches!(status, JobStatus::Failed(_) | JobStatus::Cancelled),
                status,
            }
        }).collect()
    }
}

/// Run `f` over `items` on up to `n` threads, stopping at the first error or on cancellation.
pub fn parallel<T: Sync>(ctx: &JobCtx, items: &[T], n: usize, f: impl Fn(&T) -> Result<()> + Sync) -> Result<()> {
    let next = AtomicUsize::new(0);
    let failed: Mutex<Option<Error>> = Mutex::new(None);
    std::thread::scope(|s| {
        for _ in 0..n.clamp(1, 32).min(items.len().max(1)) {
            s.spawn(|| {
                while !ctx.cancel.is_cancelled() && lock(&failed).is_none() {
                    let Some(item) = items.get(next.fetch_add(1, Ordering::Relaxed)) else { break };
                    if let Err(e) = f(item) {
                        lock(&failed).get_or_insert(e);
                        break;
                    }
                    ctx.add_item();
                }
            });
        }
    });
    ctx.check()?;
    match failed.into_inner().unwrap_or_else(|e| e.into_inner()) { Some(e) => Err(e), None => Ok(()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn wait(j: &Jobs, id: u64) -> JobView {
        for _ in 0..200 {
            let v = j.snapshot().into_iter().find(|v| v.id == id).unwrap();
            if !v.running() { return v; }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("job did not finish");
    }
    #[test]
    fn cancel_panic_and_retry() {
        let j = Jobs::default();
        let a = j.spawn(JobKind::Content, None, "slow", true, |c| c.cancel.sleep(Duration::from_secs(30)));
        j.cancel(a);
        assert_eq!(wait(&j, a).status, JobStatus::Cancelled);
        let b = j.spawn(JobKind::Content, None, "panics", false, |_| panic!("boom"));
        assert!(matches!(wait(&j, b).status, JobStatus::Failed(_)));
        let n = Arc::new(AtomicUsize::new(0));
        let n2 = n.clone();
        let c = j.spawn(JobKind::Content, None, "flaky", true, move |_| if n2.fetch_add(1, Ordering::SeqCst) == 0 { Err(Error::Network("x".into())) } else { Ok(()) });
        assert!(wait(&j, c).can_retry);
        j.retry(c);
        let again = j.snapshot()[0].id;
        assert_eq!(wait(&j, again).status, JobStatus::Done);
    }
    #[test]
    fn parallel_reports_first_error() {
        let ctx = JobCtx::default();
        let items: Vec<u32> = (0..100).collect();
        assert!(parallel(&ctx, &items, 8, |i| if *i == 50 { Err(Error::invalid("bad")) } else { Ok(()) }).is_err());
        assert!(parallel(&ctx, &items, 8, |_| Ok(())).is_ok());
    }
}
