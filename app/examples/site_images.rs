//! Turns the pictures from the test `pictures_for_the_website` (`target/ui/site-*.png`) into WebP files for the website.
//! `cargo test -p northstar --test ui pictures_for_the_website -- --ignored`, then `cargo run -p northstar --example site_images`. Needs ffmpeg.
fn main() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    for name in ["overview", "import", "discover", "performance", "privacy"] {
        let (from, to) = (root.join(format!("target/ui/site-{name}.png")), root.join(format!("website/img/{name}.webp")));
        let ok = std::process::Command::new("ffmpeg").args(["-v", "error", "-y", "-i"]).arg(&from).args(["-c:v", "libwebp", "-quality", "88", "-compression_level", "6"]).arg(&to).status().expect("ffmpeg is needed").success();
        assert!(ok, "run the test first");
        println!("{name}.webp {} KB", std::fs::metadata(&to).unwrap().len() / 1024);
    }
}