# Windows distribution build. Preserve caller flags and avoid embedding build-machine paths.
param([switch]$Offline)
$ErrorActionPreference = 'Stop'
$projectRoot = Split-Path -Parent $PSScriptRoot
Push-Location $projectRoot
$prior = $env:CARGO_ENCODED_RUSTFLAGS
$priorBuildDir = $env:CARGO_BUILD_BUILD_DIR
try {
    & ./tools/build-dir.ps1
    $flags = @()
    if ($prior) { $flags += $prior.Split([char]31) }
    elseif ($env:RUSTFLAGS) { $flags += $env:RUSTFLAGS.Split(' ', [StringSplitOptions]::RemoveEmptyEntries) }
    $cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
    foreach ($pair in @(
        @{path=$env:USERPROFILE; alias='/home'},
        @{path=$cargoHome; alias='/cargo'},
        @{path=$projectRoot; alias='/gamejetty'},
        @{path=$env:CARGO_TARGET_DIR; alias='/target'}
    )) {
        if (!$pair.path) { continue }
        $folder = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($pair.path)
        foreach ($p in @($folder, $folder.Replace('\','/'))) {
            $flags += "--remap-path-prefix=$p=$($pair.alias)"
        }
    }
    $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]31
    $build = @('build','--release','--locked')
    if ($Offline) { $build += '--offline' }
    & cargo @build
    if ($LASTEXITCODE -ne 0) { throw 'Release build failed' }
    $target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'target' }
    & ./scripts/check-binary.ps1 -File (Join-Path $target 'release/GameJetty.exe')
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $prior
    $env:CARGO_BUILD_BUILD_DIR = $priorBuildDir
    Pop-Location
}
