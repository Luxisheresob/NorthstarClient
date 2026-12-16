//! Explains crashes in plain language. All text that leaves this module is redacted.
use crate::paths::Paths;
use crate::profile::Profile;
use crate::redact::redact;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnosis { pub title: String, pub summary: String, pub steps: Vec<String>, pub excerpt: String, pub log: Option<PathBuf>,
    /// What was drawing the game when it crashed.
    pub renderer: Option<String>,
    /// The renderer was changed recently and never ran properly, so going back is the first thing to try.
    pub can_undo: bool }
impl Diagnosis {
    /// Everything on the crash page as text, for a file the player reviews and saves. Personal details are removed.
    pub fn report(&self, p: Option<&Profile>) -> String {
        let mut t = format!("NorthstarClient {} crash summary\n\n{}\n{}\n\n", crate::VERSION, self.title, self.summary);
        if let Some(p) = p { t += &format!("Minecraft {} · {}\nMemory limit {} MB\n", p.game_version, p.loader.label(), p.memory_mb); }
        if let Some(r) = &self.renderer { t += &format!("Renderer: {r}\n"); }
        for (i, s) in self.steps.iter().enumerate() { t += &format!("\n{}. {s}", i + 1); }
        t += &format!("\n\nFrom the log:\n{}\n", self.excerpt);
        if let Some(f) = &self.log { if let Ok(l) = read_tail(f, 256 << 10) { t += &format!("\nLog:\n{l}\n"); } }
        redact(&t)
    }
}

/// The last part of a log file, redacted. Large logs are cut at a line boundary.
pub fn read_tail(path: &Path, max: u64) -> std::io::Result<String> {
    let mut f = fs::File::open(path)?;
    let len = f.metadata()?.len();
    let cut = len > max;
    if cut { f.seek(SeekFrom::Start(len - max))?; }
    let mut b = vec![];
    f.take(max).read_to_end(&mut b)?;
    let t = String::from_utf8_lossy(&b);
    let t = if cut { t.split_once('\n').map(|x| x.1).unwrap_or(&t) } else { &t };
    Ok(redact(t))
}

/// Logs and crash reports of a profile, newest first.
pub fn logs(paths: &Paths, p: &Profile) -> Vec<(String, PathBuf, std::time::SystemTime)> {
    let g = p.game_dir(paths);
    let mut v: Vec<_> = [("Crash report", g.join("crash-reports")), ("Game log", g.join("logs"))].into_iter()
        .flat_map(|(k, d)| fs::read_dir(d).into_iter().flatten().flatten().map(move |e| (k, e.path())))
        .filter(|(_, p)| p.extension().is_some_and(|e| e == "log" || e == "txt"))
        .chain([("Game output", crate::launch::output_file(paths, p.id))])
        .filter_map(|(k, p)| { let m = fs::metadata(&p).ok().filter(|m| m.is_file() && m.len() > 0)?; Some((format!("{k}: {}", p.file_name()?.to_string_lossy()), p, m.modified().ok()?)) }).collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.2));
    v
}

/// Whether the mod loader gave up before the game began. It then shows a window of its own, which can stay open for long.
pub fn before_start(paths: &Paths, p: &Profile) -> bool { let t = recent(paths, p); ["Incompatible mods found", "ModResolutionException", "Some of your mods are incompatible", "Incompatible mod set", "Duplicate mods found", "DuplicateModsFoundException"].iter().any(|m| t.contains(m)) }
/// The end of the last game log and output of a profile.
pub fn recent(paths: &Paths, p: &Profile) -> String {
    let since = p.last_played.unwrap_or(0);
    // Only a report of the last session says something about it.
    let report = fs::read_dir(p.game_dir(paths).join("crash-reports")).into_iter().flatten().flatten().filter_map(|e| { let t = e.metadata().ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() as i64; (t >= since).then(|| (t, e.path())) }).max().map(|x| x.1);
    [report, Some(p.game_dir(paths).join("logs").join("latest.log")), Some(crate::launch::output_file(paths, p.id))].into_iter().flatten().map(|f| read_tail(&f, 512 * 1024).unwrap_or_default() + "\n").collect()
}

pub fn diagnose(paths: &Paths, p: &Profile, code: i32, report: Option<&Path>) -> Diagnosis {
    let out = crate::launch::output_file(paths, p.id);
    let latest = p.game_dir(paths).join("logs").join("latest.log");
    let read = |p: &Path| read_tail(p, 512 * 1024).unwrap_or_default();
    let mut text = String::new();
    for f in [report, Some(latest.as_path()), Some(out.as_path())].into_iter().flatten() { text.push_str(&read(f)); text.push('\n'); }
    let mut d = explain(&text, code);
    let items = crate::content::list(paths, p).unwrap_or_default();
    d.renderer = Some(crate::renderer::describe(paths, p, &items));
    if let Some(t) = p.renderer_trial.as_ref().filter(|t| !t.proven) {
        d.can_undo = true;
        d.summary += &format!(" The renderer was changed to “{}” and has not completed a session yet, so it may be the cause.", t.renderer);
        d.steps.insert(0, "Go back to the previous renderer. NorthstarClient kept the mod list from before the change.".into());
    } else if crate::renderer::vulkanmod(&items).is_some_and(|v| v.enabled) { d.steps.push("Switch VulkanMod off on the Performance page to find out whether it is involved.".into()); }
    d.log = report.map(Path::to_path_buf).or(Some(latest).filter(|f| f.is_file())).or(Some(out).filter(|f| f.is_file()));
    d
}

pub fn explain(text: &str, code: i32) -> Diagnosis {
    fn find<'a>(text: &str, n: &[&'a str]) -> Option<&'a str> { n.iter().find(|n| text.contains(**n)).copied() }
    let has = |n: &[&'static str]| find(text, n);
    let rules: [(&[&'static str], &str, &str, &[&str]); 9] = [
        (&["VK_ERROR_", "at net.vulkanmod.", "Failed to find a suitable GPU", "Failed to create instance"], "The Vulkan renderer stopped", "The crash happened while the game was drawing with Vulkan. Common reasons are an old graphics driver or a mod that expects OpenGL.", &["Update your graphics driver from the manufacturer's website.", "Switch back to the standard renderer on the Performance page."]),
        (&["java.lang.OutOfMemoryError", "Could not reserve enough space", "insufficient memory for the Java Runtime"], "Minecraft ran out of memory", "The game needed more memory than the profile allows, or Windows could not provide that much.", &["Raise the memory limit by 1 GB in the profile's Settings tab. If it is already high, lower it instead: Windows may not have that much free.", "Close other large programs.", "Lower the view distance."]),
        (&["UnsupportedClassVersionError", "has been compiled by a more recent version of the Java Runtime"], "The Java version does not match", "A part of the game or a mod needs a newer Java than the one that was used.", &["Set Java to “Choose automatically” in the profile's Settings tab.", "Use “Install matching Java” there if no suitable version is found."]),
        (&["Incompatible mods found", "ModResolutionException", "Some of your mods are incompatible", "requires version", "Incompatible mod set"], "Some mods don't fit together", "The mod loader stopped because a mod is missing something it needs, or was made for another version. The excerpt names it.", &["Read the excerpt: it lists which mod needs what.", "Install or update the named mod from Discover, or switch it off in the Mods tab."]),
        (&["DuplicateModsFoundException", "Duplicate mods found"], "A mod is installed twice", "Two files contain the same mod.", &["Open the Mods tab and remove the older copy."]),
        (&["MixinApplyError", "MixinTransformerError", "Mixin apply failed", "InvalidInjectionException"], "A mod could not change the game", "Usually a mod was made for a different Minecraft version, or two mods change the same thing.", &["Update your mods in the Mods tab.", "Switch off the mod named in the excerpt, then try again."]),
        (&["EXCEPTION_ACCESS_VIOLATION", "A fatal error has been detected by the Java Runtime"], "Java or a driver crashed", "The crash happened outside Minecraft's own code, most often in a graphics driver or a program that draws over the game.", &["Update your graphics driver from the manufacturer's website.", "Close overlay and recording programs and try again."]),
        (&["GLFW error 65542", "GLFW error 65543", "Pixel format not accelerated", "does not support OpenGL", "Failed to create window"], "The graphics system could not start", "Minecraft could not open a window with the graphics features it needs.", &["Install the current graphics driver from the manufacturer's website.", "If you use remote desktop, start the game on the computer itself."]),
        (&["There is not enough space on the disk", "No space left on device"], "The drive is full", "Minecraft could not save its files.", &["Free up space on the drive, then start the game again."]),
    ];
    for (needles, title, summary, steps) in rules {
        if let Some(n) = has(needles) { return Diagnosis { title: title.into(), summary: summary.into(), steps: steps.iter().map(|s| s.to_string()).collect(), excerpt: excerpt(text, n), log: None, renderer: None, can_undo: false }; }
    }
    let marker = has(&["---- Minecraft Crash Report ----", "Exception in thread", "/FATAL]", "/ERROR]", "Error:"]);
    Diagnosis {
        title: "Minecraft closed unexpectedly".into(),
        summary: format!("The game ended with code {code}. NorthstarClient does not recognise the cause, so here is the relevant part of the log."),
        steps: vec!["Start the game once more: some crashes happen only once.".into(), "If you recently added or updated a mod, switch it off and try again.".into(), "Use “Repair game files” in the profile's Settings tab.".into()],
        excerpt: match marker { Some(m) => excerpt(text, m), None => { let l: Vec<_> = text.lines().filter(|l| !l.trim().is_empty()).collect(); redact(&l[l.len().saturating_sub(25)..].join("\n")) } },
        log: None, renderer: None, can_undo: false,
    }
}
fn excerpt(text: &str, needle: &str) -> String {
    let l: Vec<&str> = text.lines().collect();
    let i = l.iter().position(|x| x.contains(needle)).unwrap_or(0);
    redact(&l[i.saturating_sub(2)..(i + 28).min(l.len())].join("\n"))
}
