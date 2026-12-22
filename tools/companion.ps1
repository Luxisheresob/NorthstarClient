# Builds the in-game mod (companion/) into core/assets/, one JAR for each Minecraft version that is supported.
# Needs JDK 21 or newer. Nothing is downloaded: every file is taken from programs that are installed on this computer.
#   26.3, 26.4  the clients as Mojang ships them, which are readable
#   1.21.11  files that Fabric Loom keeps after any mod project for 1.21.11 with Mojang's names was built once:
#            the renamed game, the name table, and Fabric's tiny-remapper, which turns the names back afterwards
# Usage: companion.ps1 [-Game 26.4,26.3,1.21.11]
param(
    [string[]]$Game = @('26.4', '26.3', '1.21.11'),
    [string]$Jdk = 'C:\Program Files\Java\jdk-25.0.4',
    [string]$Minecraft = "$env:APPDATA\.minecraft",
    [string]$Shared = "$env:LOCALAPPDATA\Northstar\shared",
    [string]$Loader = "$env:LOCALAPPDATA\Northstar\shared\libraries",
    [string]$Gradle = "$env:USERPROFILE\.gradle\caches",
    # Builds the test driver into target/ instead.
    [switch]$Driver)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$version = ([regex]'(?m)^version = "([^"]+)"').Match([IO.File]::ReadAllText("$root\Cargo.toml")).Groups[1].Value
function Find-One($folder, $filter) { $f = Get-ChildItem $folder -Recurse -Filter $filter -ErrorAction SilentlyContinue | Sort-Object FullName | Select-Object -Last 1; if (-not $f) { throw "Missing: $filter in $folder" }; $f.FullName }
function Invoke-Tool($exe, $file, $lines) { [IO.File]::WriteAllLines($file, [string[]]($lines | ForEach-Object { '"' + $_.Replace('\', '/') + '"' })); & "$Jdk\bin\$exe" "@$file"; if ($LASTEXITCODE -ne 0) { throw "$exe failed" } }

foreach ($g in $Game) {
    $renames = "$root\companion\versions\$g.txt"
    $main = "$root\core\assets\northstar-companion-$g.jar"
    $source = if ($Driver) { "$root\companion\driver" } else { "$root\companion" }
    $out = if ($Driver) { "$root\target\driver-$g.jar" } else { $main }
    # A new folder for every build, so that nothing old gets in.
    $work = "$root\target\companion\$g-$(Get-Date -Format yyyyMMdd-HHmmss-fff)"
    New-Item -ItemType Directory -Force "$work\classes" | Out-Null
    Copy-Item "$source\src" "$work\src" -Recurse
    # Interfaces of other mods, only to compile against.
    if (-not $Driver) { Copy-Item "$root\companion\stubs\*" "$work\src" -Recurse }
    # Versions before 26 ship with shortened names.
    $mapped = $g -like "1.*"
    if (-not $Driver -and (Test-Path "$root\companion\versions\$g")) { Copy-Item "$root\companion\versions\$g\*" "$work\src" -Recurse -Force }
    if (Test-Path $renames) {
        $pairs = [IO.File]::ReadAllLines($renames) | Where-Object { $_ -match ' => ' -and $_ -notmatch '^#' } | ForEach-Object { , ($_ -split ' => ', 2) }
        foreach ($f in Get-ChildItem "$work\src" -Recurse -Filter *.java) { $t = [IO.File]::ReadAllText($f.FullName); foreach ($p in $pairs) { $t = $t.Replace($p[0], $p[1]) }; [IO.File]::WriteAllText($f.FullName, $t) }
    }
    if ($mapped) {
        $client = Find-One "$Gradle\fabric-loom\minecraftMaven\net\minecraft\minecraft-merged" "minecraft-merged-$g-*.jar"
        $names = (Get-ChildItem "$Gradle\fabric-loom\$g" -Recurse -Filter mappings.tiny | Select-Object -First 1).FullName
    } else { $client = "$Minecraft\versions\$g\$g.jar", "$Shared\versions\$g\$g.jar" | Where-Object { Test-Path $_ } | Select-Object -First 1; if (-not $client) { throw "Missing: Minecraft $g" } }
    foreach ($f in "$Jdk\bin\javac.exe", $client, "$Minecraft\libraries") { if (-not (Test-Path $f)) { throw "Missing: $f" } }
    $cp = @($client) + @(Get-ChildItem $Loader, "$Minecraft\libraries" -Recurse -Filter *.jar | Where-Object { $_.Name -notmatch 'natives' -and $_.Name -notmatch '^intermediary' } | ForEach-Object FullName)
    Invoke-Tool 'javac.exe' "$work\javac.txt" (@('--release', '21', '-encoding', 'UTF-8', '-proc:none', '-nowarn', '-d', "$work\classes", '-cp', (($cp | Select-Object -Unique) -join ';')) + @(Get-ChildItem "$work\src" -Recurse -Filter *.java | ForEach-Object FullName))
    if (-not $Driver) { Remove-Item -LiteralPath "$work\classes\net" -Recurse }
    Copy-Item "$source\resources\*" "$work\classes" -Recurse
    $meta = "$work\classes\fabric.mod.json"
    [IO.File]::WriteAllText($meta, [IO.File]::ReadAllText($meta).Replace('@VERSION@', $version).Replace('@GAME@', $g))
    if ($mapped) {
        # Only the classes: names of the game go back to the ones Fabric uses while it runs.
        $tools = @(Find-One "$Gradle\modules-2" 'tiny-remapper-0.11*.jar'; Find-One "$Gradle\modules-2" 'mapping-io-0.8*.jar'; 'asm', 'asm-commons', 'asm-tree', 'asm-util', 'asm-analysis' | ForEach-Object { Find-One "$Gradle\modules-2\files-2.1\org.ow2.asm\$_" "$_-9*.jar" })
        & "$Jdk\bin\jar.exe" --create --no-manifest --file "$work\named.jar" -C "$work\classes" dev
        Invoke-Tool 'java.exe' "$work\remap.txt" @('-cp', ($tools -join ';'), 'net.fabricmc.tinyremapper.Main', "$work\named.jar", "$work\renamed.jar", $names, 'named', 'intermediary', $client, '--mixin')
        Remove-Item -LiteralPath "$work\classes\dev" -Recurse
        Push-Location "$work\classes"; try { & "$Jdk\bin\jar.exe" --extract --file "$work\renamed.jar" } finally { Pop-Location }
    }
    # The same sources give the same file: fixed dates.
    & "$Jdk\bin\jar.exe" --create --no-manifest --date=2026-01-01T00:00:00Z --file "$work\out.jar" -C "$work\classes" .
    if ($LASTEXITCODE -ne 0) { throw 'The companion could not be packed' }
    Copy-Item "$work\out.jar" $out -Force
    "$out $((Get-Item $out).Length) bytes, version $version for Minecraft $g"
}