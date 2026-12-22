//! Writes the launcher's icon as `target/ui/icon.png`, for places that ask for a picture of it.
fn main() {
    let to = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().join("target/ui/icon.png");
    image::RgbaImage::from_raw(1024, 1024, northstar_ui::art::icon_rgba(1024)).unwrap().save(&to).unwrap();
    println!("{}", to.display());
}
