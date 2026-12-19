# Builds the release and packs it into dist\. Run the tests first: cargo test --workspace
#   .\tools\package.ps1                            without a signature, for tests
#   .\tools\package.ps1 -Thumbprint <certificate>  signs NorthstarClient.exe with tools\sign.ps1
#   .\tools\package.ps1 -Signed <NorthstarClient.exe>    packs a program that was built here and signed by a signing service
param([string]$Thumbprint, [string]$Signed)
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot)
. .\env.ps1
# Rust writes the full path of every source file into the program, and with it the name of the Windows user.
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { "$env:USERPROFILE\.cargo" }
$env:CARGO_ENCODED_RUSTFLAGS = @("--remap-path-prefix=$env:USERPROFILE=home", "--remap-path-prefix=$PWD=northstar", "--remap-path-prefix=$cargoHome=cargo") -join [char]0x1f
cargo build --release --locked -p northstar
if ($LASTEXITCODE) { throw 'The build failed.' }
$bytes = [IO.File]::ReadAllBytes("$PWD\target\release\NorthstarClient.exe")
foreach ($e in [Text.Encoding]::GetEncoding(28591), [Text.Encoding]::Unicode) {
    $text = $e.GetString($bytes).Replace('/', '\')
    foreach ($p in "$PWD", $env:USERPROFILE, "\Users\$env:USERNAME\") { if ($text.IndexOf($p, [StringComparison]::OrdinalIgnoreCase) -ge 0) { throw "The program contains the folder '$p'." } }
}
$meta = cargo metadata --format-version 1 --locked --filter-platform x86_64-pc-windows-gnu | ConvertFrom-Json
if ($LASTEXITCODE) { throw 'cargo metadata failed.' }
$version = ($meta.packages | Where-Object name -eq 'northstar').version
$name = "NorthstarClient-$version-windows-x64"
$dir = "dist\$name"
# Emptied, not deleted: Windows keeps the folder while a NorthstarClient that was started from it is open.
if (Test-Path $dir) { Get-ChildItem $dir -Force | Remove-Item -Recurse -Force }
New-Item -ItemType Directory -Force $dir, "$dir\docs" | Out-Null
Copy-Item target\release\NorthstarClient.exe, README.md, LICENSE $dir
if ($Signed) {
    $sig = Get-AuthenticodeSignature -LiteralPath $Signed
    if ($sig.Status -ne 'Valid') { throw "'$Signed' has no valid signature ($($sig.Status))." }
    if ((Get-Item -LiteralPath $Signed).VersionInfo.ProductVersion -ne $version) { throw "'$Signed' is not version $version." }
    Copy-Item -LiteralPath $Signed "$dir\NorthstarClient.exe" -Force
} elseif ($Thumbprint) { & "$PSScriptRoot\sign.ps1" -Thumbprint $Thumbprint -File "$dir\NorthstarClient.exe" }
Copy-Item docs\*.md "$dir\docs"

# Only crates that end up in the program, not build or test tools.
$nodes = @{}; $meta.resolve.nodes | ForEach-Object { $nodes[$_.id] = $_ }
$seen = @{}; $todo = New-Object Collections.Stack
$todo.Push(($meta.packages | Where-Object name -eq 'northstar').id)
while ($todo.Count) { $id = $todo.Pop(); if ($seen[$id]) { continue }; $seen[$id] = 1
    foreach ($d in $nodes[$id].deps) { if ($d.dep_kinds | Where-Object { $null -eq $_.kind }) { $todo.Push($d.pkg) } } }
$out = New-Object Text.StringBuilder
[void]$out.AppendLine("NorthstarClient includes the following open-source components.`n")
$missing = @()
foreach ($p in $meta.packages | Where-Object { $seen[$_.id] -and $_.source } | Sort-Object name, version) {
    [void]$out.AppendLine("=" * 78); [void]$out.AppendLine("$($p.name) $($p.version)`nLicence: $($p.license)`n$($p.repository)`n")
    $root = Split-Path $p.manifest_path
    $texts = @(Get-ChildItem $root -File | Where-Object Name -match '^(LICEN[CS]E|COPYING|NOTICE|UNLICENSE)')
    if (Test-Path "$root\fonts") { $texts += Get-ChildItem "$root\fonts" -File -Filter *.txt }
    if (-not $apache) { $apache = $texts | Where-Object { $_.Name -match 'APACHE' -and (Select-String $_.FullName -Pattern 'END OF TERMS AND CONDITIONS' -Quiet) } | Select-Object -First 1 }
    if (-not $texts -and $p.license -notmatch 'Apache-2.0') { throw "No licence text for $($p.name)" }
    if (-not $texts) { [void]$out.AppendLine("Used under the Apache License 2.0. Its full text is at the end of this file.`n"); $missing += "$($p.name) ($($p.license))" }
    foreach ($t in $texts) { [void]$out.AppendLine([IO.File]::ReadAllText($t.FullName).Trim()); [void]$out.AppendLine() }
}
[void]$out.AppendLine("=" * 78); [void]$out.AppendLine([IO.File]::ReadAllText($apache.FullName))
[IO.File]::WriteAllText("$PWD\$dir\THIRD_PARTY_LICENSES.txt", $out.ToString())
if ($missing) { "Components whose package has no licence file (Apache-2.0 text added): $($missing -join ', ')" }

$zip = "dist\$name.zip"
if (Test-Path $zip) { Remove-Item $zip }
Compress-Archive $dir $zip
$hash = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLower()
[IO.File]::WriteAllText("$PWD\$zip.sha256", "$hash  $name.zip`n")
$sig = Get-AuthenticodeSignature "$dir\NorthstarClient.exe"
if ($sig.Status -eq 'Valid') { "Signed by $($sig.SignerCertificate.GetNameInfo('SimpleName', $false))" } else { 'Not signed. Windows warns about an unknown publisher. See docs\RELEASING.md.' }
"$zip  $([Math]::Round((Get-Item $zip).Length / 1MB, 1)) MB  SHA-256 $hash"
