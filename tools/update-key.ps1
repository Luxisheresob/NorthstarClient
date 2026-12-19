# The key that signs launcher updates. It is kept in Windows Credential Manager and never written to this folder.
# Every launcher accepts updates from this key only. If it is lost, no launcher that is already out there can be updated.
#
#   .\tools\update-key.ps1                    shows the public half, which belongs in core\src\updates.rs
#   .\tools\update-key.ps1 -New               makes the key, unless there is one
#   .\tools\update-key.ps1 -Backup <file>     saves a copy, locked with a password that you choose
#   .\tools\update-key.ps1 -Restore <file>    brings the key back, for example on a new computer
param([switch]$New, [string]$Backup, [string]$Restore)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
if ($Backup) { $Backup = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Backup) }
if ($Restore) { $Restore = (Resolve-Path -LiteralPath $Restore).ProviderPath }
if ($Backup -and $Backup.StartsWith("$root\", 'OrdinalIgnoreCase')) { throw 'Save the copy outside the project folder, which is published.' }
if ($Backup -and (Test-Path -LiteralPath $Backup)) { throw "'$Backup' exists already." }

function Read-Password([string]$ask) {
    $s = Read-Host $ask -AsSecureString
    $p = [Runtime.InteropServices.Marshal]::SecureStringToBSTR($s)
    try { [Runtime.InteropServices.Marshal]::PtrToStringBSTR($p) } finally { [Runtime.InteropServices.Marshal]::ZeroFreeBSTR($p) }
}
Push-Location $root
try {
    . .\env.ps1
    cargo build -q -p northstar-core --example release_file
    if ($LASTEXITCODE) { throw 'The tool could not be built.' }
    $tool = "$root\target\debug\examples\release_file.exe"
    if ($New) { & $tool new }
    elseif ($Backup -or $Restore) {
        $OutputEncoding = New-Object Text.UTF8Encoding $false
        if ($Backup) {
            'Choose a password for the copy, at least 12 characters. Nothing appears while you type. Without it, the copy is useless.'
            $p = Read-Password 'Password'
            if ($p.Length -lt 12) { throw 'That is shorter than 12 characters. Nothing was saved.' }
            if ($p -cne (Read-Password 'The same password again')) { throw 'The two are not the same. Nothing was saved.' }
            $p | & $tool backup $Backup
        } else { Read-Password 'Password of the copy' | & $tool restore $Restore }
    } else { & $tool public }
    if ($LASTEXITCODE) { throw 'That did not work. See the line above.' }
} finally { Pop-Location }
