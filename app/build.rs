include!("src/art.rs");

/// Classic ICO container with uncompressed 32-bit images.
fn ico(sizes: &[usize]) -> Vec<u8> {
    let mut images = vec![];
    for &s in sizes {
        let px = icon_rgba(s);
        let mut b = vec![];
        b.extend(40u32.to_le_bytes());
        b.extend((s as i32).to_le_bytes());
        b.extend((2 * s as i32).to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend(32u16.to_le_bytes());
        b.extend([0u8; 24]);
        for y in (0..s).rev() {
            for x in 0..s {
                let p = &px[(y * s + x) * 4..][..4];
                b.extend([p[2], p[1], p[0], p[3]]);
            }
        }
        b.resize(b.len() + s.div_ceil(32) * 4 * s, 0); // unused 1-bit mask
        images.push((s, b));
    }
    let mut out = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut at = 6 + 16 * images.len();
    for (s, b) in &images {
        let d = if *s >= 256 { 0 } else { *s as u8 };
        out.extend([d, d, 0, 0, 1, 0, 32, 0]);
        out.extend((b.len() as u32).to_le_bytes());
        out.extend((at as u32).to_le_bytes());
        at += b.len();
    }
    for (_, b) in images {
        out.extend(b);
    }
    out
}

const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity type="win32" name="NorthstarClient.Launcher" version="@VERSION@.0"/>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges><requestedExecutionLevel level="asInvoker" uiAccess="false"/></requestedPrivileges></security></trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application><supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/></application></compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings><longPathAware xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">true</longPathAware><dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness></windowsSettings></application>
  <dependency><dependentAssembly><assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/></dependentAssembly></dependency>
</assembly>"#;

fn main() {
    println!("cargo:rerun-if-changed=src/art.rs");
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_WINDOWS").is_err() {
        return;
    }
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    std::fs::write(out.join("northstar.ico"), ico(&[256, 64, 48, 32, 24, 16])).unwrap();
    let v = std::env::var("CARGO_PKG_VERSION").unwrap();
    std::fs::write(out.join("northstar.manifest"), MANIFEST.replace("@VERSION@", &v)).unwrap();
    let n = v.split('.').chain(["0"]).collect::<Vec<_>>().join(",");
    let rc = format!(
        "1 ICON \"northstar.ico\"\n1 24 \"northstar.manifest\"\n1 VERSIONINFO\nFILEVERSION {n}\nPRODUCTVERSION {n}\nFILEOS 0x40004\nFILETYPE 1\nBEGIN\nBLOCK \"StringFileInfo\"\nBEGIN\nBLOCK \"040904b0\"\nBEGIN\nVALUE \"CompanyName\", \"NorthstarClient project\"\nVALUE \"ProductName\", \"NorthstarClient\"\nVALUE \"InternalName\", \"NorthstarClient\"\nVALUE \"FileDescription\", \"NorthstarClient, an unofficial Minecraft launcher\"\nVALUE \"LegalCopyright\", \"NorthstarClient contributors, MIT License\"\nVALUE \"OriginalFilename\", \"NorthstarClient.exe\"\nVALUE \"FileVersion\", \"{v}\"\nVALUE \"ProductVersion\", \"{v}\"\nEND\nEND\nBLOCK \"VarFileInfo\"\nBEGIN\nVALUE \"Translation\", 0x409, 1200\nEND\nEND\n"
    );
    std::fs::write(out.join("northstar.rc"), rc).unwrap();
    // Relative names only: windres can't handle spaces in paths.
    let ok = std::process::Command::new("windres").current_dir(&out).args(["-i", "northstar.rc", "-O", "coff", "-o", "northstar.res.o"]).status().expect("windres is part of the toolchain").success();
    assert!(ok, "windres could not embed the icon and manifest");
    println!("cargo:rustc-link-arg-bins={}", out.join("northstar.res.o").display());
}