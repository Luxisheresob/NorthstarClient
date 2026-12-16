# Signs a program with a code-signing certificate and checks the result. No extra tools are needed.
# The certificate must come from an authority that Windows trusts and must appear in your Windows certificate store,
# as it does with a USB token or a cloud signing app such as SimplySign. This script never sees the private key.
#
#   .\tools\sign.ps1                                          lists the certificates you can use
#   .\tools\sign.ps1 -Thumbprint <40 characters> -File <exe>  signs
#
# A certificate that Windows does not trust is refused, because other people would still see a warning.
param([string]$Thumbprint, [string]$File, [string]$TimestampServer = 'http://time.certum.pl')
$ErrorActionPreference = 'Stop'
$all = @(Get-ChildItem Cert:\CurrentUser\My, Cert:\LocalMachine\My -CodeSigningCert | Where-Object { $_.HasPrivateKey -and $_.NotAfter -gt (Get-Date) })
if (-not $Thumbprint) {
    if (-not $all) { 'There is no code-signing certificate on this computer. See docs\RELEASING.md for how to get one.'; return }
    $all | Select-Object Thumbprint, NotAfter, Subject, Issuer | Format-List
    return
}
if (-not $File -or -not (Test-Path $File -PathType Leaf)) { throw "There is no file '$File'." }
$cert = $all | Where-Object Thumbprint -eq ($Thumbprint -replace '[^0-9A-Fa-f]') | Select-Object -First 1
if (-not $cert) { throw 'No valid code-signing certificate with this thumbprint was found. If it is in the cloud or on a token, connect it first.' }

# Work on a copy, so that a failure leaves the file as it was.
$path = (Resolve-Path $File).Path
$copy = Join-Path (Split-Path $path) ('signing-' + (Split-Path $path -Leaf))
Copy-Item -LiteralPath $path -Destination $copy -Force
try {
    # The time stamp keeps the signature valid after the certificate has expired. The service receives only a checksum.
    $null = Set-AuthenticodeSignature -LiteralPath $copy -Certificate $cert -HashAlgorithm SHA256 -IncludeChain NotRoot -TimestampServer $TimestampServer
    $sig = Get-AuthenticodeSignature -LiteralPath $copy
    if ($sig.Status -ne 'Valid') { throw "Windows does not accept the signature ($($sig.Status)): $($sig.StatusMessage)" }
    if (-not $sig.TimeStamperCertificate) { throw 'The signature has no time stamp. Try again, or use another -TimestampServer.' }
    Move-Item -LiteralPath $copy -Destination $path -Force
} finally { if (Test-Path -LiteralPath $copy) { Remove-Item -LiteralPath $copy -Force } }
"Signed $path`n  Publisher: $($sig.SignerCertificate.GetNameInfo('SimpleName', $false))`n  Time stamp: $($sig.TimeStamperCertificate.GetNameInfo('SimpleName', $false))"