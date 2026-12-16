# Puts the project-local Rust and GCC on PATH for this PowerShell session only.
$tc = Join-Path $PSScriptRoot '.toolchain'
if (Test-Path "$tc\cargo\bin\cargo.exe") {
    $env:RUSTUP_HOME = "$tc\rustup"
    $env:CARGO_HOME = "$tc\cargo"
    $gcc = "$tc\winlibs\mingw64\bin"
    if ($env:PATH -notlike "*$gcc*") { $env:PATH = "$tc\cargo\bin;$gcc;$env:PATH" }
    # GCC adds this object through a spec that breaks when the toolchain path contains a space.
    # NorthstarClient embeds its own manifest, so the default one is not needed.
    Get-ChildItem "$tc\winlibs" -Recurse -Filter default-manifest.o | Rename-Item -NewName default-manifest.o.unused
}