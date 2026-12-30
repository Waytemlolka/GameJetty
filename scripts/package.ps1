#requires -Version 7.2
# Release artifacts are built locally. This command never installs or publishes.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$OutputDir,
    [string]$Makensis='makensis.exe',
    [string]$CargoAbout='cargo-about'
)
$ErrorActionPreference='Stop'
$root=$ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputDir)
$compiler=(Get-Command $Makensis -CommandType Application | Select-Object -First 1).Source
$about=(Get-Command $CargoAbout -CommandType Application | Select-Object -First 1).Source
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    function Assert-GJClean {
        $state=git status --porcelain --untracked-files=all
        if($LASTEXITCODE -ne 0 -or $state){throw 'Use a clean Git checkout for packaging.'}
    }
    function Get-GJOfflineReadme([string]$Text) {
        # Keep the docs useful without the web gallery or external image requests.
        $Text=$Text -replace '(?ms)^<!-- web-only -->\r?\n.*?^<!-- /web-only -->\r?(\n|$)', ''
        $Text=$Text -replace '(?m)^!\[[^\]\r\n]+\]\(docs/images/[^)]+\)\r?\n?', ''
        if($Text -match '<!-- /?web-only -->|docs/images/'){
            throw 'Review web-only sections in the packaged README.'
        }
        $Text -replace '\]\((CONTRIBUTING|PERF|CHANGELOG|ROADMAP|docs/GUIDE(?:\.ru)?)\.md(?=[)#])', '](https://github.com/Waytemlolka/GameJetty/blob/main/$1.md'
    }
    function Get-GJArchiveFiles([string]$Zip) {
        $archive=[IO.Compression.ZipFile]::OpenRead($Zip)
        try {
            foreach($item in $archive.Entries) {
                if(!$item.Name){continue}
                $stream=$item.Open()
                try {
                    [pscustomobject]@{Name=$item.FullName;Hash=(Get-FileHash -InputStream $stream).Hash}
                } finally {$stream.Dispose()}
            }
        } finally {$archive.Dispose()}
    }
    Assert-GJClean
    & ./tools/check-source.ps1
    $commit=git rev-parse --verify HEAD
    if($LASTEXITCODE -ne 0){throw 'Missing source revision'}
    $meta=cargo metadata --locked --offline --format-version 1 --no-deps | ConvertFrom-Json
    if($LASTEXITCODE -ne 0 -or $meta.packages.name -ne 'gamejetty'){throw 'Missing Cargo metadata'}
    $version=$meta.packages[0].version
    if($version -notmatch '^\d+\.\d+\.\d+$'){throw 'Unexpected release version'}
    $bundle=Join-Path $root "GameJetty-v$version"
    $setup="$bundle-Setup.exe"
    $assistant="$bundle-Setup-Check.exe"
    $portable="$bundle-portable.zip"
    $source="$bundle-source.zip"
    $manifest=Join-Path $root 'SHA256SUMS.txt'
    foreach($path in $bundle,$setup,$assistant,$portable,$source,$manifest){
        if(Test-Path -LiteralPath $path){throw "Refusing to overwrite $path"}
    }
    $tracked=@(git ls-tree -r --name-only $commit)
    if($LASTEXITCODE -ne 0){throw 'Could not list source files'}
    if($tracked -cnotcontains 'LICENSE' -or $meta.packages[0].license -cne 'MIT'){
        throw 'Expected an MIT-licensed release with a tracked LICENSE file.'
    }
    & ./tools/notices.ps1 -CargoAbout $about -Check
    # A copied source tree may keep older modification times than the previous EXE.
    $priorRevision=$env:GAMEJETTY_PACKAGE_REVISION
    try {
        $env:GAMEJETTY_PACKAGE_REVISION=$commit
        & ./scripts/build-release.ps1 -Offline
    } finally {
        $env:GAMEJETTY_PACKAGE_REVISION=$priorRevision
    }
    $target=if($env:CARGO_TARGET_DIR){$env:CARGO_TARGET_DIR}else{'target'}
    $binary=(Get-Item -LiteralPath (Join-Path $target 'release/GameJetty.exe')).VersionInfo
    $copyright=Get-Content -LiteralPath LICENSE | Where-Object { $_ -match '^Copyright ' }
    if(!$copyright -or $binary.LegalCopyright -cne $copyright -or $binary.ProductVersion -cne $version){
        throw 'The EXE does not match the license or package version. Check the build directory.'
    }
    $rustRoot=rustc --print sysroot
    if($LASTEXITCODE -ne 0){throw 'Rust sysroot unavailable'}
    $payload=@(
        (Join-Path $target 'release/GameJetty.exe')
        'README.md','README.ru.md','LICENSE','PRIVACY.md','SECURITY.md','THIRD-PARTY-NOTICES.txt'
        'assets/Geist-OFL.txt','assets/OFL.txt'
        (Join-Path $rustRoot 'share/doc/rust/COPYRIGHT-library.html')
    )
    $null=New-Item -ItemType Directory -Path $bundle
    foreach($file in $payload){
        if($file -in 'README.md','README.ru.md') {
            $text=Get-GJOfflineReadme (Get-Content -LiteralPath $file -Raw)
            [IO.File]::WriteAllText((Join-Path $bundle $file),$text)
        } else {
            Copy-Item -LiteralPath $file -Destination $bundle
        }
    }
    $exe=Join-Path $bundle 'GameJetty.exe'
    & ./installer/build.ps1 -InputDir $bundle -OutputFile $setup -Makensis $compiler -Version $version
    & ./scripts/check-binary.ps1 -File $setup
    & ./tools/setup-assistant/build.ps1 -Setup $setup -OutputFile $assistant -Version $version
    & ./scripts/check-binary.ps1 -File $assistant
    $files=@($payload|ForEach-Object {Join-Path $bundle (Split-Path -Leaf $_)})
    Compress-Archive -LiteralPath $files -DestinationPath $portable
    $expected=foreach($path in $files){
        [pscustomobject]@{Name=(Split-Path -Leaf $path);Hash=(Get-FileHash -LiteralPath $path).Hash}
    }
    if(Compare-Object $expected @(Get-GJArchiveFiles $portable) -Property Name,Hash){throw 'Portable content mismatch'}
    git -c core.autocrlf=false archive --format=zip --prefix=GameJetty/ -o $source $commit
    if($LASTEXITCODE -ne 0){throw 'git archive failed'}
    $names=@($tracked|ForEach-Object {"GameJetty/$_"})
    if(Compare-Object $names @((Get-GJArchiveFiles $source).Name)){throw 'Source archive mismatch'}
    Assert-GJClean
    $checksums=foreach($file in $exe,$portable,$setup,$assistant,$source){
        $relative=[IO.Path]::GetRelativePath($bundle,$file).Replace('\','/')
        (Get-FileHash -LiteralPath $file).Hash.ToLowerInvariant()+'  '+$relative
    }
    $checksums|Set-Content -LiteralPath (Join-Path $bundle 'SHA256SUMS.txt') -Encoding ascii
    # Use flat file names for the checksum file distributed with release assets.
    $public=foreach($file in $portable,$setup,$assistant,$source){
        (Get-FileHash -LiteralPath $file).Hash.ToLowerInvariant()+'  '+(Split-Path -Leaf $file)
    }
    $public|Set-Content -LiteralPath $manifest -Encoding ascii
    "GameJetty v$version | $commit | $($files.Count) portable files | $($names.Count) source files"
    $checksums
} finally {
    Pop-Location
}
