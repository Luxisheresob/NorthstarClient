//! Turns pictures from the interface tests (`target/ui`) into small lossless WebP files for the website.
//! `cargo run -p northstar --example site_images`
fn main() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let out = root.join("website/img");
    std::fs::create_dir_all(&out).unwrap();
    for (from, to) in [("normal-mods", "profile"), ("16-selection", "discover"), ("normal-performance", "performance"), ("normal-settings-Privacy", "privacy")] {
        let i = image::open(root.join(format!("target/ui/{from}.png"))).expect("run the interface tests first").to_rgb8();
        let f = out.join(format!("{to}.webp"));
        i.save(&f).unwrap();
        println!("{} {}x{} {} bytes", f.file_name().unwrap().to_string_lossy(), i.width(), i.height(), std::fs::metadata(&f).unwrap().len());
    }
}
