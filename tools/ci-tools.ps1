#Requires -Version 7.2
# Download build tools into a new directory without changing PATH or installing them.
[CmdletBinding()]
param([Parameter(Mandatory)][string]$Directory)
$ErrorActionPreference = 'Stop'
$root = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Directory)
if (Test-Path -LiteralPath $root) { throw 'Choose a new directory for the build tools.' }
$null = New-Item -ItemType Directory -Path $root
function Assert-GJToolHash([string]$Archive, [string]$Digest) {
    if ((Get-FileHash -LiteralPath $Archive -Algorithm SHA256).Hash -ne $Digest) {
        throw "Archive checksum mismatch for $(Split-Path -Leaf $Archive)"
    }
}
function Receive-GJArchive([string]$File, [string]$Uri, [string]$Digest) {
    $target = Join-Path $root $File
    Invoke-WebRequest -Uri $Uri -OutFile $target -MaximumRetryCount 2 -TimeoutSec 90
    Assert-GJToolHash $target $Digest
    return $target
}

$audit = Receive-GJArchive 'cargo-audit.zip' `
    'https://github.com/rustsec/rustsec/releases/download/cargo-audit/v0.23.0/cargo-audit-x86_64-pc-windows-msvc-v0.23.0.zip' `
    'aafeb61206730029601a72e669a12231f8674427e6248d02f6cb382cb36d56b4'
$about = Receive-GJArchive 'cargo-about.tar.gz' `
    'https://github.com/EmbarkStudios/cargo-about/releases/download/0.9.3/cargo-about-0.9.3-x86_64-pc-windows-msvc.tar.gz' `
    '9e2942533ef1c592c4a70bdb384cae1550a3f5fc9ae40379b6662e3d2f16fe02'

# Use only the bundled upstream NSIS zip, never any package installation scripts.
$nsisPackage = Receive-GJArchive 'nsis.portable.nupkg' `
    'https://community.chocolatey.org/api/v2/package/nsis.portable/3.13.0' `
    'c3597a5bbb40521bad9e762b3175b8bcde4768fb8a51376471a3d8293a2e86f2'
$nsis = Join-Path $root 'nsis.zip'
$archive = [IO.Compression.ZipFile]::OpenRead($nsisPackage)
try {
    [IO.Compression.ZipFileExtensions]::ExtractToFile($archive.GetEntry('tools/nsis-3.13.zip'), $nsis)
} finally { $archive.Dispose() }
Assert-GJToolHash $nsis 'ba63dffc4410ee89193e1cb5a41989991bd77c61068da17e3156d136b7b0b3d8'
[IO.Compression.ZipFile]::ExtractToDirectory($audit, $root)
[IO.Compression.ZipFile]::ExtractToDirectory($nsis, $root)
& tar.exe -xzf $about -C $root
if ($LASTEXITCODE) { throw 'Could not extract cargo-about.' }
[pscustomobject]@{
    Audit = (Get-Item -LiteralPath (Join-Path $root 'cargo-audit-x86_64-pc-windows-msvc-v0.23.0/cargo-audit.exe')).FullName
    CargoAbout = (Get-Item -LiteralPath (Join-Path $root 'cargo-about-0.9.3-x86_64-pc-windows-msvc/cargo-about.exe')).FullName
    Makensis = (Get-Item -LiteralPath (Join-Path $root 'nsis-3.13/makensis.exe')).FullName
}
