# Called from the project root by verify.ps1 and build-release.ps1. Both restore
# the caller's environment. Cargo still places the EXE in the chosen target dir.
$ErrorActionPreference = 'Stop'
if ($env:CARGO_BUILD_BUILD_DIR) { return }
$paths = cargo metadata --format-version 1 --offline --locked --no-deps | ConvertFrom-Json
if ($LASTEXITCODE -or !$paths.build_directory) { throw 'Expected Cargo 1.101 with build-directory support.' }
if ($paths.build_directory -notmatch '[^\x00-\x7f]') { return }

# Some Windows GNU ld and dlltool versions misread non-ASCII object paths.
# Use a per-workspace Cargo cache only when needed. Never alter global config.
foreach ($base in @($env:LOCALAPPDATA, $env:CARGO_HOME, $env:TEMP)) {
    if ($base -match '^[A-Za-z]:[\\/]' -and $base -notmatch '[^\x00-\x7f]' -and
        (Test-Path -LiteralPath $base -PathType Container)) {
        $env:CARGO_BUILD_BUILD_DIR = Join-Path $base 'GameJettyBuild\{workspace-path-hash}'
        Write-Host 'Using a separate GameJettyBuild directory for MinGW intermediates.'
        return
    }
}
throw 'Set CARGO_BUILD_BUILD_DIR to a short, writable, ASCII-only directory for this project.'
