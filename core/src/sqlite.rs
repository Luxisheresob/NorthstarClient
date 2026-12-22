//! Reads other launchers' lists through the SQLite that is part of Windows. Databases are only ever opened for reading.
use crate::error::{Error, Result};
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::path::Path;
use std::sync::LazyLock;
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};

type Handle = *mut c_void;
struct Api {
    open: unsafe extern "system" fn(*const c_char, *mut Handle, c_int, *const c_char) -> c_int,
    close: unsafe extern "system" fn(Handle) -> c_int,
    wait: unsafe extern "system" fn(Handle, c_int) -> c_int,
    prepare: unsafe extern "system" fn(Handle, *const c_char, c_int, *mut Handle, *mut *const c_char) -> c_int,
    step: unsafe extern "system" fn(Handle) -> c_int,
    columns: unsafe extern "system" fn(Handle) -> c_int,
    text: unsafe extern "system" fn(Handle, c_int) -> *const c_char,
    finish: unsafe extern "system" fn(Handle) -> c_int,
}
#[allow(clippy::missing_transmute_annotations)] // The types are written out in `Api`.
static API: LazyLock<Option<Api>> = LazyLock::new(|| {
    let name = crate::sys::wide("winsqlite3.dll");
    // SAFETY: the name is NUL terminated and only the Windows system folder is searched. Each function is given the
    // signature that sqlite3.h documents for its name, and the library is never unloaded.
    unsafe {
        let lib = LoadLibraryExW(name.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        if lib.is_null() { return None; }
        macro_rules! get { ($n:literal) => { std::mem::transmute(GetProcAddress(lib, concat!($n, "\0").as_ptr())?) } }
        Some(Api { open: get!("sqlite3_open_v2"), close: get!("sqlite3_close"), wait: get!("sqlite3_busy_timeout"), prepare: get!("sqlite3_prepare_v2"), step: get!("sqlite3_step"), columns: get!("sqlite3_column_count"), text: get!("sqlite3_column_text"), finish: get!("sqlite3_finalize") })
    }
});

struct Db(&'static Api, Handle);
impl Drop for Db { fn drop(&mut self) { /* SAFETY: opened by `rows` and closed once. */ unsafe { (self.0.close)(self.1); } } }
struct Query(&'static Api, Handle);
impl Drop for Query { fn drop(&mut self) { /* SAFETY: prepared by `rows` and finalised once, before its database. */ unsafe { (self.0.finish)(self.1); } } }

/// All rows of one query, as text.
pub fn rows(file: &Path, sql: &str) -> Result<Vec<Vec<Option<String>>>> {
    let bad = |c: c_int| Error::Invalid(format!("{} could not be read (code {c})", file.file_name().unwrap_or_default().to_string_lossy()));
    let api = API.as_ref().ok_or_else(|| Error::Setup("This Windows version has no SQLite".into()))?;
    if !file.is_file() { return Err(bad(14)); }
    let path = CString::new(file.to_string_lossy().as_bytes()).map_err(|_| bad(14))?;
    let sql = CString::new(sql).map_err(|_| bad(1))?;
    // SAFETY: all texts are NUL terminated and outlive the calls. Handles are released by their guards, also after an
    // error, and column texts are copied before the next step.
    unsafe {
        let mut h = std::ptr::null_mut();
        let r = (api.open)(path.as_ptr(), &mut h, 1 /* read only */, std::ptr::null());
        let db = Db(api, h);
        if r != 0 { return Err(bad(r)); }
        (api.wait)(db.1, 2000);
        let mut q = std::ptr::null_mut();
        let r = (api.prepare)(db.1, sql.as_ptr(), -1, &mut q, std::ptr::null_mut());
        let q = Query(api, q);
        if r != 0 { return Err(bad(r)); }
        let mut out = vec![];
        loop {
            match (api.step)(q.1) {
                100 => out.push((0..(api.columns)(q.1)).map(|n| { let t = (api.text)(q.1, n); (!t.is_null()).then(|| CStr::from_ptr(t).to_string_lossy().into_owned()) }).collect()),
                101 => return Ok(out),
                c => return Err(bad(c)),
            }
        }
    }
}
/// Run statements on a new or existing file. Only tests need this: the launcher never writes to a database.
#[doc(hidden)]
pub fn write_for_tests(file: &Path, sql: &[&str]) {
    let api = API.as_ref().expect("winsqlite3.dll");
    let path = CString::new(file.to_string_lossy().as_bytes()).unwrap();
    for s in sql {
        let s = CString::new(*s).unwrap();
        // SAFETY: as in `rows`.
        unsafe {
            let (mut h, mut q) = (std::ptr::null_mut(), std::ptr::null_mut());
            assert_eq!((api.open)(path.as_ptr(), &mut h, 6, std::ptr::null()), 0);
            let db = Db(api, h);
            assert_eq!((api.prepare)(db.1, s.as_ptr(), -1, &mut q, std::ptr::null_mut()), 0);
            let q = Query(api, q);
            assert_eq!((api.step)(q.1), 101);
        }
    }
}
