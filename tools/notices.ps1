#requires -Version 7.2
<#
.SYNOPSIS
Build or verify the third-party notices for the Windows x64 GNU package.
.DESCRIPTION
Run cargo fetch --locked first. This script uses the local crate cache and
cargo-about 0.9.3 in offline mode. Temporary Cargo metadata stays outside the release.
.EXAMPLE
./tools/notices.ps1 -CargoAbout cargo-about -Check
#>
[CmdletBinding()]
param(
    [string]$CargoAbout = 'cargo-about',
    [switch]$Check
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$target = 'x86_64-pc-windows-gnu'
$root = Split-Path $PSScriptRoot -Parent
$outFile = Join-Path $root 'THIRD-PARTY-NOTICES.txt'
$aboutExe = (Get-Command -Name $CargoAbout -CommandType Application).Source
$encoding = [Text.UTF8Encoding]::new($false, $true)
$lf = [string][char]10

function Normalize-Notice([string]$Text) {
    $text = ($Text -replace '\r\n?', $lf) -replace '(?m)[ \t]+$', ''
    return $text.Trim([char]10)
}

function Read-Notice([string]$Path) {
    $text = Normalize-Notice ([IO.File]::ReadAllText($Path, $encoding))
    if (!$text) { throw "Empty attribution document in $(Split-Path $Path -Leaf)" }
    return $text
}

function Get-CrateFile($Package, [string]$RelativePath) {
    $dir = Split-Path $Package.manifest_path -Parent
    return Read-Notice (Join-Path $dir $RelativePath)
}

# Some workspace packages omit the workspace license or name it in a way that
# cargo-about cannot infer. Only replace the generic template for reviewed cases.
function Get-ReviewedNotice($Package, $Iced) {
    $key = "$($Package.name) $($Package.version)"
    if ($Package.name -like 'iced_*' -and $Package.repository -eq $Iced.repository) {
        return Get-CrateFile $Iced 'LICENSE'
    }
    if ($Package.repository -eq 'https://github.com/microsoft/windows-rs') {
        return Get-CrateFile $Package 'license-mit'
    }
    switch ($key) {
        'dpi 0.1.2'                  { return Get-CrateFile $Package 'LICENSE-LIBM-MIT' }
        'libm 0.2.16'                { return Get-CrateFile $Package 'LICENSE.txt' }
        'gpu-alloc 0.6.2'            { return Read-Notice "$PSScriptRoot/notices/gpu-alloc.txt" }
        'gpu-alloc-types 0.3.1'      { return Read-Notice "$PSScriptRoot/notices/gpu-alloc.txt" }
        'gpu-descriptor 0.3.2'       { return Read-Notice "$PSScriptRoot/notices/gpu-descriptor.txt" }
        'gpu-descriptor-types 0.2.0' { return Read-Notice "$PSScriptRoot/notices/gpu-descriptor.txt" }
        'profiling 1.0.18'           { return Read-Notice "$PSScriptRoot/notices/profiling.txt" }
        'svg_fmt 0.4.5'              { return Read-Notice "$PSScriptRoot/notices/svg_fmt.txt" }
        default { throw "Missing copyright notice for $key. Review the upstream source before updating." }
    }
}

# Keep the report independent of locale, dependency traversal order and line endings.
$groups = [Collections.Generic.SortedDictionary[string,object]]::new([StringComparer]::Ordinal)
function Add-Notice([string]$Identifier, [string]$Text, [string]$Use) {
    $body = Normalize-Notice $Text
    if (!$body -or $body -match '(?i)<year>|<copyright holders?>|\[fullname\]') {
        throw "Unresolved license template for $Use"
    }
    $key = $Identifier + $lf + $body
    if (!$groups.ContainsKey($key)) {
        $groups[$key] = [Collections.Generic.SortedSet[string]]::new([StringComparer]::Ordinal)
    }
    [void]$groups[$key].Add($Use)
}

$priorEncoding = [Console]::OutputEncoding
Push-Location $root
try {
    [Console]::OutputEncoding = $encoding
    $version = & $aboutExe --version
    if ($LASTEXITCODE -ne 0 -or $version -ne 'cargo-about 0.9.3') {
        throw 'Use cargo-about 0.9.3 for a reproducible report.'
    }
    # cargo-about requires --output-file in PowerShell to avoid encoding errors.
    $temporary = [IO.Path]::GetTempFileName()
    try {
        & $aboutExe generate --locked --offline --fail --target $target --format json --output-file $temporary
        if ($LASTEXITCODE -ne 0) { throw 'cargo-about failed. Populate the cache with cargo fetch --locked.' }
        $report = [IO.File]::ReadAllText($temporary, $encoding) | ConvertFrom-Json -AsHashtable -Depth 100
    } finally {
        Remove-Item -LiteralPath $temporary -Force
    }
    $packages = @($report.crates.package)
    $iced = $packages | Where-Object name -eq 'iced'
    $seen = [Collections.Generic.SortedSet[string]]::new([StringComparer]::Ordinal)
    $overrides = 0
    foreach ($license in $report.licenses) {
        foreach ($use in $license.used_by) {
            $pkg = $use.crate
            $id = $license.id
            $key = "$($pkg.name) $($pkg.version)"
            $text = $license.text
            if ($id -eq 'MIT' -and $text.Contains('<copyright holders>')) {
                $overrides++
                if ($key -in 'zune-core 0.4.12','zune-jpeg 0.4.21' -and $pkg.license -match '\bZlib\b') {
                    # These versions include a Zlib option and the matching LICENSE-ZLIB upstream.
                    $id = 'Zlib'
                    $text = Read-Notice "$PSScriptRoot/notices/zune-zlib.txt"
                } else {
                    $text = Get-ReviewedNotice $pkg $iced
                }
            }
            Add-Notice $id $text $key
            [void]$seen.Add($key)
        }
    }

    # Reject missing/extra packages even if cargo-about reports success.
    $tree = & cargo tree --locked --offline --target $target --edges normal,build --prefix none --format '{p}'
    if ($LASTEXITCODE -ne 0) { throw 'Could not verify the Windows dependency graph.' }
    $expected = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    foreach ($line in $tree) {
        if ($line -notmatch '^(\S+) v(\S+)') { throw 'Unrecognized cargo tree output.' }
        if ($Matches[1] -ne 'gamejetty') { [void]$expected.Add("$($Matches[1]) $($Matches[2])") }
    }
    if (!$seen.SetEquals($expected) -or $seen.Count -ne $packages.Count) {
        throw 'The notices and the locked Windows build tree differ.'
    }

    # Include nested copyright and attribution documents bundled with the crates.
    foreach ($p in $packages) {
        $dir = Split-Path $p.manifest_path -Parent
        $label = "$($p.name) $($p.version)"
        foreach ($name in 'NOTICE','NOTICE.txt','NOTICES.md','COPYRIGHT') {
            if (Test-Path -LiteralPath (Join-Path $dir $name) -PathType Leaf) {
                Add-Notice 'Attribution' (Get-CrateFile $p $name) "$label / $name"
            }
        }
        switch ($p.name) {
            'iced_core'    { Add-Notice 'Apache-2.0' (Get-CrateFile $p 'src/layout/DRUID_LICENSE') "$label / Druid layout" }
            'tracing-core' { Add-Notice 'MIT' (Get-CrateFile $p 'src/spin/LICENSE') "$label / spin" }
            'harfrust'     { Add-Notice 'MIT' (Get-CrateFile $p 'scripts/ms-use/COPYING') "$label / ms-use" }
            'rustybuzz'    { Add-Notice 'MIT' (Get-CrateFile $p 'scripts/ms-use/COPYING') "$label / ms-use" }
        }
    }

    Add-Notice 'MIT' (Read-Notice "$PSScriptRoot/notices/rust-mit.txt") 'Rust standard library. See also COPYRIGHT-library.html in the Windows distribution.'
    Add-Notice 'Zlib' (Read-Notice "$PSScriptRoot/notices/nsis-zlib.txt") 'NSIS 3.13, Windows installer (zlib compression)'

    # Keep both the font name-table notices and the accompanying OFL documents.
    Add-Notice 'OFL-1.1' (Read-Notice "$root/assets/Geist-OFL.txt") 'Geist Sans / Copyright 2024 The Geist Project Authors (https://github.com/vercel/geist-font)'
    Add-Notice 'OFL-1.1' (Read-Notice "$root/assets/OFL.txt") 'Inter / Copyright 2016 The Inter Project Authors (https://github.com/rsms/inter)'
    Add-Notice 'Attribution' 'Copyright (C) 2020 by original authors @ fontello.com' 'Iced-Icons.ttf / iced_graphics'

    $lines = [Collections.Generic.List[string]]::new()
    $lines.Add('GameJetty | Third-party notices')
    $lines.Add('Windows x64 / x86_64-pc-windows-gnu')
    $lines.Add('')
    $lines.Add("Includes $($seen.Count) Rust packages from the Windows build graph, fonts,")
    $lines.Add('embedded components, the Rust standard library and the Windows installer.')
    $lines.Add('The following notices apply to their respective third-party components.')
    $lines.Add('The GameJetty source archive includes tools/notices/SOURCES.md for provenance.')
    foreach ($group in $groups.GetEnumerator()) {
        $parts = $group.Key -split $lf,2
        $lines.Add('')
        $lines.Add('=' * 72)
        $lines.Add($parts[0])
        foreach ($name in $group.Value) { $lines.Add("  $name") }
        $lines.Add('')
        $lines.Add($parts[1])
    }
    $result = ($lines -join $lf) + $lf
    if ($result -match '(?i)\b[a-z]:[\\/]|/(users|home)/[^/\s]+/\.cargo/|\x00|\uFFFD') {
        throw 'A local path or malformed text was found in the generated report.'
    }
    if ($Check) {
        if (!(Test-Path -LiteralPath $outFile -PathType Leaf) -or
            (Read-Notice $outFile) -cne (Normalize-Notice $result)) {
            throw 'THIRD-PARTY-NOTICES.txt is missing or stale. Regenerate it with tools/notices.ps1.'
        }
    } else {
        [IO.File]::WriteAllText($outFile, $result, $encoding)
    }
    "Notices OK. Packages=$($seen.Count) reviewed=$overrides sections=$($groups.Count)"
} finally {
    Pop-Location
    [Console]::OutputEncoding = $priorEncoding
}
