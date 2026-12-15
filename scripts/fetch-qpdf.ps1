# Downloads QPDF 12.4.2 for Windows into tools\qpdf (or -Dest), where PDF Manager finds it when
# run from the source folder, and checks its SHA-256.
#
#   powershell -ExecutionPolicy Bypass -File scripts\fetch-qpdf.ps1 [-Target windows-x86_64|windows-arm64] [-Dest folder]
#
# Both Windows targets use the MSVC builds (much faster than the MinGW one); their zips include the Visual C++ runtime files in bin.
# Release page: https://github.com/qpdf/qpdf/releases/tag/v12.4.2
param(
    [string]$Target = '',
    [string]$Dest = ''
)
$ErrorActionPreference = 'Stop'
$Version = '12.4.2'
$Base = "https://github.com/qpdf/qpdf/releases/download/v$Version"

if (-not $Target) {
    $Target = if ($env:PROCESSOR_ARCHITECTURE -eq 'ARM64') { 'windows-arm64' } else { 'windows-x86_64' }
}
switch ($Target) {
    'windows-x86_64' { $zip = "qpdf-$Version-msvc64.zip";    $sha = 'db87077e683630c1217e0e8f9a20a9749d952ab676e881c3689187763a5de25d' }
    'windows-arm64'  { $zip = "qpdf-$Version-msvc-arm64.zip"; $sha = '2b5d7740a2513d8a841116692dc2cf7efe83f35262386ebab18bed35fbf15ab1' }
    default { throw "Unknown target: $Target" }
}
if (-not $Dest) { $Dest = Join-Path (Split-Path $PSScriptRoot -Parent) 'tools\qpdf' }

$tmp = Join-Path ([IO.Path]::GetTempPath()) ("qpdf-" + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force $tmp | Out-Null
try {
    # Downloads are kept in tools\download so a second run (or a cached GitHub build) skips the download.
    $cacheDir = Join-Path (Split-Path $PSScriptRoot -Parent) 'tools\download'
    New-Item -ItemType Directory -Force $cacheDir | Out-Null
    $cached = Join-Path $cacheDir $zip
    $zipPath = Join-Path $tmp $zip
    if (Test-Path $cached) {
        Write-Host "Using the saved copy of $zip"
        Copy-Item $cached $zipPath
    } else {
        Write-Host "Downloading $zip ..."
        Invoke-WebRequest "$Base/$zip" -OutFile $zipPath
        Copy-Item $zipPath $cached
    }
    $actual = (Get-FileHash $zipPath -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($actual -ne $sha) { throw "Checksum mismatch for ${zip}: expected $sha, got $actual" }

    $unpacked = Join-Path $tmp 'unpacked'
    Expand-Archive $zipPath -DestinationPath $unpacked
    # The zip may hold a top folder (qpdf-12.4.2-...); the program wants bin\qpdf.exe under Dest.
    $exe = Get-ChildItem $unpacked -Recurse -Filter qpdf.exe | Where-Object { $_.Directory.Name -eq 'bin' } | Select-Object -First 1
    if (-not $exe) { throw "qpdf.exe wasn't found in $zip" }
    $root = $exe.Directory.Parent.FullName

    if (Test-Path $Dest) { Remove-Item $Dest -Recurse -Force }
    New-Item -ItemType Directory -Force (Split-Path $Dest -Parent) | Out-Null
    # Only the bin folder is needed to run; leave out docs, headers and libraries.
    New-Item -ItemType Directory -Force $Dest | Out-Null
    Copy-Item (Join-Path $root 'bin') (Join-Path $Dest 'bin') -Recurse
    # The app only runs qpdf.exe; these two extra tools are not needed.
    foreach ($extra in 'fix-qdf.exe', 'zlib-flate.exe') {
        $path = Join-Path $Dest "bin\$extra"
        if (Test-Path $path) { Remove-Item $path -Force }
    }
    Write-Host "QPDF $Version ($Target) is in $Dest"
    & (Join-Path $Dest 'bin\qpdf.exe') --version | Select-Object -First 1
}
finally {
    if (Test-Path $tmp) { Remove-Item $tmp -Recurse -Force -ErrorAction SilentlyContinue }
}
