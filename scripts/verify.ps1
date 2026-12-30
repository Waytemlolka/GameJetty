# Run from PowerShell 7 on the Windows desktop. No Steam account actions.
param([switch]$LocalSteam,[switch]$NoWindow,[int]$MotionRuns=1)
$ErrorActionPreference="Stop"
Push-Location (Split-Path -Parent $PSScriptRoot)
$priorBuildDir=$env:CARGO_BUILD_BUILD_DIR
try{
    & ./tools/build-dir.ps1
    function Invoke-GameJettyCargo {
        & cargo @args
        if($LASTEXITCODE -ne 0){throw "cargo $args failed"}
    }
    Invoke-GameJettyCargo fmt --all "--" --check
    Invoke-GameJettyCargo clippy --locked --all-targets "--" -D warnings
    Invoke-GameJettyCargo test --locked --all-targets
    if($LocalSteam){Invoke-GameJettyCargo test --locked local_audit "--" --ignored --nocapture}
    & ./scripts/build-release.ps1
    if(!$NoWindow){
        Invoke-GameJettyCargo test --locked native_tray_roundtrip "--" --ignored
        $dir=if($env:CARGO_TARGET_DIR){$env:CARGO_TARGET_DIR}else{"target"}
        & ./scripts/measure.ps1 -File (Join-Path $dir "release/GameJetty.exe") -Games 300 -CheckTray
        & ./scripts/check-motion.ps1 -File (Join-Path $dir "release/GameJetty.exe") -Runs $MotionRuns -MinFrames 30
    }
}finally{
    $env:CARGO_BUILD_BUILD_DIR=$priorBuildDir
    Pop-Location
}
