# Builds PDF Manager for Windows in release mode and packs it with QPDF:
#
#   powershell -ExecutionPolicy Bypass -File scripts\package.ps1 [-Target windows-x86_64|windows-arm64] [-Toolchain name]
#
# Result: dist\pdfmanager-<target>.zip holding pdfmanager.exe and the qpdf folder, which the
# program finds next to itself. Nothing else needs installing.
#
# -Toolchain picks a Rust toolchain, for example stable-x86_64-pc-windows-gnu when the Windows SDK
# isn't installed (see README.md); by default the normal MSVC one is used.
param(
    [string]$Target = '',
    [string]$Toolchain = ''
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
Set-Location $root

if (-not $Target) {
    $Target = if ($env:PROCESSOR_ARCHITECTURE -eq 'ARM64') { 'windows-arm64' } else { 'windows-x86_64' }
}
$stage = Join-Path $root "dist\pdfmanager-$Target"
if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
New-Item -ItemType Directory -Force $stage | Out-Null

& (Join-Path $PSScriptRoot 'fetch-qpdf.ps1') -Target $Target -Dest (Join-Path $stage 'qpdf')

Write-Host 'Building PDF Manager (release)...'
if ($Toolchain) { cargo "+$Toolchain" build --release } else { cargo build --release }
if ($LASTEXITCODE -ne 0) { throw 'The build failed; see the messages above.' }
Copy-Item (Join-Path $root 'target\release\pdfmanager.exe') $stage

# Optional code signing. A signed program avoids most "unknown publisher" and SmartScreen warnings.
# Set WINDOWS_CERT_PFX_BASE64 (a .pfx certificate, base64-encoded) and WINDOWS_CERT_PASSWORD to
# turn it on; without them the package is made unsigned, as before.
if ($env:WINDOWS_CERT_PFX_BASE64) {
    $pfx = Join-Path ([IO.Path]::GetTempPath()) ("cert-" + [guid]::NewGuid().ToString('N') + '.pfx')
    [IO.File]::WriteAllBytes($pfx, [Convert]::FromBase64String($env:WINDOWS_CERT_PFX_BASE64))
    try {
        $signtool = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin" -Recurse -Filter signtool.exe -ErrorAction SilentlyContinue |
            Where-Object { $_.FullName -match 'x64' } | Sort-Object FullName -Descending | Select-Object -First 1
        if (-not $signtool) { throw 'signtool.exe was not found (install the Windows SDK).' }
        & $signtool.FullName sign /fd SHA256 /f $pfx /p $env:WINDOWS_CERT_PASSWORD /tr http://timestamp.digicert.com /td SHA256 (Join-Path $stage 'pdfmanager.exe')
        if ($LASTEXITCODE -ne 0) { throw 'Signing failed.' }
        Write-Host 'Signed pdfmanager.exe'
    } finally { Remove-Item $pfx -Force -ErrorAction SilentlyContinue }
} else {
    Write-Host 'No signing certificate set: pdfmanager.exe is not signed.'
}

# Everything the program needs must be there, and the bundled QPDF must run.
foreach ($needed in 'pdfmanager.exe', 'qpdf\bin\qpdf.exe') {
    if (-not (Test-Path (Join-Path $stage $needed))) { throw "Missing from the package: $needed" }
}
& (Join-Path $stage 'qpdf\bin\qpdf.exe') --version | Select-Object -First 1
if ($LASTEXITCODE -ne 0) { throw 'The bundled QPDF does not run.' }

$zip = Join-Path $root "dist\pdfmanager-$Target.zip"
if (Test-Path $zip) { Remove-Item $zip -Force }
Compress-Archive -Path $stage -DestinationPath $zip
# A checksum file next to the zip lets anyone confirm their download is intact and unchanged.
$hash = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLowerInvariant()
"$hash  $(Split-Path $zip -Leaf)" | Set-Content "$zip.sha256" -Encoding ascii
Write-Host "Made $zip (SHA-256 $hash)"
