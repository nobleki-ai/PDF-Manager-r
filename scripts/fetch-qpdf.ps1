# Downloads QPDF 12.4.3 for Windows into tools\qpdf (or -Dest), where PDF Manager finds it when
# run from the source folder, and checks its SHA-256.
#
#   powershell -ExecutionPolicy Bypass -File scripts\fetch-qpdf.ps1 [-Target windows-x86_64|windows-arm64] [-Dest folder]
#
# windows-x86_64 uses the MinGW build (it needs no Visual C++ runtime); windows-arm64 the MSVC one.
# Release page: https://github.com/qpdf/qpdf/releases/tag/v12.4.3
param(
    [string]$Target = '',
    [string]$Dest = ''
)
$ErrorActionPreference = 'Stop'
$Version = '12.4.3'
$Base = "https://github.com/qpdf/qpdf/releases/download/v$Version"

if (-not $Target) {
    $Target = if ($env:PROCESSOR_ARCHITECTURE -eq 'ARM64') { 'windows-arm64' } else { 'windows-x86_64' }
}
switch ($Target) {
    'windows-x86_64' { $zip = "qpdf-$Version-mingw64.zip";    $sha = 'a57bcfb65b55586401a53a70a723c5ab831cbfcd88333ed230e401ba10b885fb' }
    'windows-arm64'  { $zip = "qpdf-$Version-msvc-arm64.zip"; $sha = 'b3dbb3a1e478b3cecdb9d0b35fefc5477e06eb3aeeede91443998c6885dc39b6' }
    default { throw "Unknown target: $Target" }
}
if (-not $Dest) { $Dest = Join-Path (Split-Path $PSScriptRoot -Parent) 'tools\qpdf' }

$tmp = Join-Path ([IO.Path]::GetTempPath()) ("qpdf-" + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force $tmp | Out-Null
try {
    Write-Host "Downloading $zip ..."
    $zipPath = Join-Path $tmp $zip
    Invoke-WebRequest "$Base/$zip" -OutFile $zipPath
    $actual = (Get-FileHash $zipPath -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($actual -ne $sha) { throw "Checksum mismatch for ${zip}: expected $sha, got $actual" }

    $unpacked = Join-Path $tmp 'unpacked'
    Expand-Archive $zipPath -DestinationPath $unpacked
    # The zip may hold a top folder (qpdf-12.4.3-...); the program wants bin\qpdf.exe under Dest.
    $exe = Get-ChildItem $unpacked -Recurse -Filter qpdf.exe | Where-Object { $_.Directory.Name -eq 'bin' } | Select-Object -First 1
    if (-not $exe) { throw "qpdf.exe wasn't found in $zip" }
    $root = $exe.Directory.Parent.FullName

    if (Test-Path $Dest) { Remove-Item $Dest -Recurse -Force }
    New-Item -ItemType Directory -Force (Split-Path $Dest -Parent) | Out-Null
    Copy-Item $root $Dest -Recurse
    Write-Host "QPDF $Version ($Target) is in $Dest"
    & (Join-Path $Dest 'bin\qpdf.exe') --version | Select-Object -First 1
}
finally {
    if (Test-Path $tmp) { Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue }
}
