# Writes version, date, size and checksum of the packed release into website\index.html.
# Run tools\package.ps1 first. Without -DownloadUrl the page says "Windows build coming soon".
#
#   .\tools\site.ps1
#   .\tools\site.ps1 -DownloadUrl https://releases.example.org/NorthstarClient-0.3.0-windows-x64.zip
#
# With -DownloadUrl the button appears only if the program is signed and the hosted file is the same
# as the one in dist\. Nothing is uploaded. -Unsigned allows a program without a signature; the page then says so
# next to the button.
#
# With -DownloadUrl it also writes website\release.json, signed with the key from tools\update-key.ps1. Launchers that
# look for updates read it there. Its text is the list "New in" of this version in website\index.html.
param([string]$DownloadUrl, [switch]$Unsigned)
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot)
$version = [regex]::Match([IO.File]::ReadAllText("$PWD\Cargo.toml"), '(?m)^version = "([^"]+)"').Groups[1].Value
$name = "NorthstarClient-$version-windows-x64"
$zip = Get-Item "dist\$name.zip"
$hash = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLower()
$en = [Globalization.CultureInfo]::InvariantCulture
$date = $zip.LastWriteTime.ToString('d MMMM yyyy', $en)
$size = ($zip.Length / 1MB).ToString('0.0', $en) + ' MB (' + $zip.Length.ToString('N0', $en) + ' bytes)'

if ($DownloadUrl) {
    $u = [Uri]$DownloadUrl
    if ($u.Scheme -ne 'https' -or $u.Query -or $u.UserInfo -or [Security.SecurityElement]::Escape($DownloadUrl) -ne $DownloadUrl) { throw 'The address must be a plain https:// address.' }
    $sig = Get-AuthenticodeSignature "dist\$name\NorthstarClient.exe"
    if ($sig.Status -ne 'Valid' -and -not ($Unsigned -and $sig.Status -eq 'NotSigned')) { throw "NorthstarClient.exe has no valid signature ($($sig.Status)). Sign it, then run tools\package.ps1 again." }
    $tmp = [IO.Path]::GetTempFileName()
    try {
        Invoke-WebRequest $DownloadUrl -OutFile $tmp -UseBasicParsing
        if ((Get-FileHash $tmp -Algorithm SHA256).Hash.ToLower() -ne $hash) { throw 'The hosted file is not the one in dist\.' }
    } finally { Remove-Item $tmp -ErrorAction SilentlyContinue }
    $get = "    <a class=`"download`" href=`"$DownloadUrl`">Download for Windows</a>"
    $about = "    Version $version, $(($zip.Length / 1MB).ToString('0.0', $en)) MB. <a href=`"#release`">Release notes and checksum</a>"
    $state = "    <p><a class=`"download`" href=`"$DownloadUrl`">Download for Windows</a></p>`n    <p>Unpack the zip file and run <code>NorthstarClient.exe</code>. Compare the checksum if you want to be sure that the file is the right one.</p>"
    if ($sig.Status -eq 'NotSigned') {
        $about = $about.Replace("$version, ", "$version, not signed yet, ")
        $state += "`n    <p><strong>This version is not signed yet.</strong> Windows may warn about an unknown publisher. Download it only from this page or from our GitHub project, and compare the checksum below. If you would rather wait for a signed version, that is a good choice too.</p>"
    }
    $label = 'Released'
} else {
    $get = "    <strong class=`"soon`">Windows build coming soon</strong>"
    $about = "    Version $version is being tested. <a href=`"#release`">Release notes, and why there is no download yet</a>"
    $state = "    <p><strong>There is no public download yet.</strong> One thing is missing: a signature that proves the program is ours. It is requested. Until then, don't trust a file that claims to be NorthstarClient.</p>"
    $label = 'Test build, not published'
}
$facts = "      <tr><th scope=`"row`">Version</th><td>$version</td></tr>`n      <tr><th scope=`"row`">$label</th><td>$date</td></tr>`n      <tr><th scope=`"row`">Size</th><td>$size</td></tr>`n      <tr><th scope=`"row`">SHA-256</th><td><code>$hash</code></td></tr>"

$file = "$PWD\website\index.html"
$t = [IO.File]::ReadAllText($file).Replace("`r`n", "`n")
foreach ($p in @(('download', $get), ('version', $about), ('status', $state), ('facts', $facts))) {
    $a = $t.IndexOf("<!-- $($p[0]):start"); $b = $t.IndexOf("<!-- $($p[0]):end -->")
    if ($a -lt 0 -or $b -lt $a) { throw "The marks for '$($p[0])' are missing in index.html." }
    $a = $t.IndexOf("`n", $a) + 1; $b = $t.LastIndexOf("`n", $b) + 1
    $t = $t.Remove($a, $b - $a).Insert($a, $p[1] + "`n")
}
$feed = "$PWD\website\release.json"
if ($DownloadUrl) {
    $new = [regex]::Match($t, "(?s)<h3>New in $([regex]::Escape(($version -replace '\.0$')))</h3>\s*<ul>(.*?)</ul>")
    if (-not $new.Success) { throw "index.html has no list 'New in $($version -replace '\.0$')'." }
    $notes = ([regex]::Matches($new.Groups[1].Value, '(?s)<li>(.*?)</li>') | ForEach-Object { [char]0x2022 + ' ' + [Net.WebUtility]::HtmlDecode(($_.Groups[1].Value -replace '<[^>]+>')).Trim() }) -join "`n"
    $tmp = [IO.Path]::GetTempFileName()
    try {
        [IO.File]::WriteAllText($tmp, $notes, (New-Object Text.UTF8Encoding $false))
        . .\env.ps1
        cargo run -q -p northstar-core --example release_file -- sign $zip.FullName $DownloadUrl $tmp $feed
        if ($LASTEXITCODE) { throw 'The release file could not be signed.' }
    } finally { Remove-Item $tmp -ErrorAction SilentlyContinue }
} elseif (Test-Path $feed) { Remove-Item $feed }
[IO.File]::WriteAllText($file, $t, (New-Object Text.UTF8Encoding $false))
"website\index.html: $version, $size, $(if ($DownloadUrl) { 'download button on' } else { 'coming soon' })"
