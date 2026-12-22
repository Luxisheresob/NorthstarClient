#![windows_subsystem = "windows"]
use northstar_core::net::Http;
use northstar_core::paths::{Paths, read_json_or_recover};
use northstar_core::settings::Settings;
use northstar_core::sys::WindowsCredentials;
use northstar_core::updates;
use northstar_ui::{App, art, backend::Backend};
use std::sync::{Arc, RwLock};

fn fatal(text: &str) {
    rfd::MessageDialog::new().set_level(rfd::MessageLevel::Error).set_title("NorthstarClient could not start").set_description(text).show();
}

fn main() {
    // Helper mode: ask the graphics driver about Vulkan, print the answer and end. See `gpu::probe`.
    if std::env::args().nth(1).as_deref() == Some(northstar_core::gpu::PROBE_ARG) {
        use std::io::Write;
        let _ = std::io::stdout().write_all(&serde_json::to_vec(&northstar_core::gpu::probe_here()).unwrap_or_default());
        return;
    }
    if std::env::args().nth(1).as_deref() == Some(updates::VERSION_ARG) {
        use std::io::Write;
        let _ = std::io::stdout().write_all(northstar_core::VERSION.as_bytes());
        return;
    }
    let updated = std::env::args().nth(1).as_deref() == Some(updates::UPDATED_ARG);
    let paths = match Paths::discover() {
        Ok(p) => p,
        Err(e) => return fatal(&format!("{e}\n\n{}", e.hint())),
    };
    // One window per data folder: two launchers writing the same files would lose changes.
    let lock = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(paths.root.join("northstar.lock"));
    let _lock = match lock {
        // After an update, the old version may still be closing.
        Ok(f) if (0..if updated { 80 } else { 1 }).any(|n| { if n > 0 { std::thread::sleep(std::time::Duration::from_millis(250)); } f.try_lock().is_ok() }) => f,
        Ok(_) => return fatal("NorthstarClient is already running. Look for its window in the taskbar."),
        Err(e) => return fatal(&format!("The data folder {} can't be written to: {e}", paths.root.display())),
    };
    northstar_core::logging::init(&paths.logs());
    paths.clear_staging();
    let (mut settings, warning) = read_json_or_recover::<Settings>(&paths.settings());
    settings.sanitize();
    let privacy = Arc::new(RwLock::new(settings.privacy.clone()));
    let (backend, rx) = Backend::new(paths, Http::new(privacy.clone()), privacy, Arc::new(WindowsCredentials));
    if let Ok(exe) = std::env::current_exe() {
        backend.set_prober(exe.clone());
        std::thread::spawn(move || updates::tidy(&exe));
    }
    let b = backend.clone();
    std::thread::spawn(move || northstar_core::cache::trim_images(&b.paths));
    let mut viewport = egui::ViewportBuilder::default()
            .with_title("NorthstarClient")
        .with_inner_size([1180.0, 760.0])
        .with_min_inner_size([760.0, 520.0])
        .with_icon(egui::IconData { rgba: art::icon_rgba(64), width: 64, height: 64 });
    // For testing: "x,y" opens the window there without taking the keyboard focus.
    let at = std::env::var("NORTHSTAR_TEST_WINDOW").ok().and_then(|v| v.split_once(',').and_then(|(x, y)| Some((x.trim().parse::<f32>().ok()?, y.trim().parse::<f32>().ok()?))));
    if let Some((x, y)) = at {
        viewport = viewport.with_position([x, y]).with_active(false);
    }
    let options = eframe::NativeOptions { viewport, centered: at.is_none(), ..Default::default() };
    if let Err(e) = eframe::run_native("NorthstarClient", options, Box::new(move |cc| Ok(Box::new(App::new(&cc.egui_ctx, backend, rx, settings, warning))))) {
        northstar_core::logging::error(format!("window: {e}"));
        fatal(&format!("The window could not be opened: {e}\n\nNorthstarClient needs OpenGL 2.0 or newer. Update your graphics driver and try again."));
    }
}
