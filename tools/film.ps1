# Makes website\film\ again: the film in two sizes and two formats, its sound and its still pictures.
# Needs Python 3, ffmpeg and Microsoft Edge or Chrome. No window opens. Takes about ten minutes and 8 GB for a while.
#
#   .\tools\film.ps1
param([string]$Work = "$env:TEMP\northstar-film")
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot)
. .\env.ps1
New-Item -ItemType Directory -Force $Work | Out-Null
$out = "$PWD\website\film"
function Test-Step($what) { if ($LASTEXITCODE -ne 0) { throw "$what failed." } }

# The launcher draws its own library page, at twice the usual sharpness.
cargo test -p northstar --test ui picture_for_the_film -- --ignored; Test-Step 'The picture of the launcher'
python tools\film\film.py sound "$Work\sound.wav"; Test-Step 'The sound'
python tools\film\film.py video "$Work\northstar.mkv"; Test-Step 'The film'
python tools\film\film.py video "$Work\northstar-phone.mkv" --phone --fps 30 --size 1280x720; Test-Step 'The film for phones'
python tools\film\film.py stills "$Work\wide" '13.2,29.95' --sub 16; Test-Step 'The still pictures'
python tools\film\film.py stills "$Work\sky" '11.7' --sub 16 --bare; Test-Step 'The still sky'
python tools\film\film.py stills "$Work\phone" '29.95' --sub 16 --phone --size 1280x720; Test-Step 'The still picture for phones'

# AV1 with 10 bits keeps the dark sky smooth. Older devices get H.264. Opus adds a little at the end, so it stops 20 ms early.
$convert = 'scale=out_color_matrix=bt709:out_range=tv,format='
$colour = '-color_primaries', 'bt709', '-color_trc', 'bt709', '-colorspace', 'bt709', '-color_range', 'tv'
foreach ($f in @(('northstar', 37, 25, '4000k', '4.2'), ('northstar-phone', 38, 26, '1500k', '3.1'))) {
    $name = $f[0]; $in = '-i', "$Work\$name.mkv", '-i', "$Work\sound.wav"
    ffmpeg -v error -y @in -vf ($convert + 'yuv420p10le') @colour -c:v libsvtav1 -preset 4 -crf $f[1] -g 240 -svtav1-params tune=0 -af atrim=0:29.98 -c:a libopus -b:a 96k "$out\$name.webm"; Test-Step $name
    ffmpeg -v error -y @in -vf ($convert + 'yuv420p') @colour -c:v libx264 -preset slow -refs 4 -level $f[4] -crf $f[2] -maxrate $f[3] -bufsize 8M -profile:v high -c:a aac -b:a 128k -t 30 -movflags +faststart "$out\$name.mp4"; Test-Step $name
}
foreach ($p in @(('sky\11.7', 'sky', 80), ('wide\13.2', 'poster', 80), ('wide\29.95', 'end', 86), ('phone\29.95', 'end-phone', 84))) { ffmpeg -v error -y -i "$Work\$($p[0]).png" -c:v libwebp -quality $p[2] -compression_level 6 "$out\$($p[1]).webp"; Test-Step $p[1] }
Remove-Item -Recurse -Force $Work
Get-ChildItem $out | ForEach-Object { '{0,-22} {1,7:N0} KB' -f $_.Name, ($_.Length / 1KB) }