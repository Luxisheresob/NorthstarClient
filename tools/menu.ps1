# Makes the picture behind Minecraft's menus from our own film: 4K high, and wider than that so that it can sway.
# Needs what tools\film.ps1 needs, and a JDK. Run tools\companion.ps1 afterwards.
param([string]$Jdk = 'C:\Program Files\Java\jdk-25.0.4', [double]$At = 17.4)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot; $work = "$root\target\menu"; $out = "$root\companion\resources\assets\northstar_companion"
New-Item -ItemType Directory -Force $work | Out-Null
# So many frames a second that nothing moves within one: no motion blur. Without the avatar.
cmd /c "python `"$root\tools\film\film.py`" stills `"$work`" $At --size 5312x2988 --fps 1000000 --bare 2>&1"
$still = "$work\$At.png"
& ffmpeg -v error -y -i $still -vf 'crop=4224:2160:418:0' "$work\menu.png"
# A trace of grain hides steps in the dark gradients.
& ffmpeg -v error -y -i "$work\menu.png" -vf 'noise=alls=2' -pix_fmt yuvj444p -qmin 1 -q:v 1 "$out\menu.jpg"
& "$Jdk\bin\java.exe" "$root\tools\film\Menu.java" "$work\menu.png" $out
Get-Item "$out\menu.jpg", "$out\glare.png", "$out\spark.png", "$out\nebula.png", "$out\stars.txt" | ForEach-Object { "$($_.Name) $($_.Length) bytes" }