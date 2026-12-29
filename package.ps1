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
Push-Location $PSScriptRoot
try {
    function Assert-GJClean {
        $state=git status --porcelain --untracked-files=all
        if($LASTEXITCODE -ne 0 -or $state){throw 'Use a clean Git checkout for packaging.'}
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
    $commit=git rev-parse --verify HEAD
    if($LASTEXITCODE -ne 0){throw 'Missing source revision'}
    $meta=cargo metadata --locked --offline --format-version 1 --no-deps | ConvertFrom-Json
    if($LASTEXITCODE -ne 0 -or $meta.packages.name -ne 'gamejetty'){throw 'Missing Cargo metadata'}
    $version=$meta.packages[0].version
    if($version -notmatch '^\d+\.\d+\.\d+$'){throw 'Unexpected release version'}
    $bundle=Join-Path $root "GameJetty-v$version"
    $setup="$bundle-Setup.exe"
    $portable="$bundle-portable.zip"
    $source="$bundle-source.zip"
    foreach($path in $bundle,$setup,$portable,$source){
        if(Test-Path -LiteralPath $path){throw "Refusing to overwrite $path"}
    }
    $tracked=@(git ls-tree -r --name-only $commit)
    if($LASTEXITCODE -ne 0 -or ($tracked -match '\.(json|vdf|acf|csv|log|dmp|exe|dll|zip|pem|key|pdb)$') -or
       ($tracked -match '(^|/)\.env') -or ($tracked -match '\.jpg$' -notmatch '^assets/demo/') -or
       @($tracked -match '^assets/demo/.*\.jpg$').Count -ne 72){throw 'Review unexpected source contents'}
    & ./tools/notices.ps1 -CargoAbout $about -Check
    & ./build-release.ps1 -Offline
    $target=if($env:CARGO_TARGET_DIR){$env:CARGO_TARGET_DIR}else{'target'}
    $rustRoot=rustc --print sysroot
    if($LASTEXITCODE -ne 0){throw 'Rust sysroot unavailable'}
    $payload=@(
        (Join-Path $target 'release/GameJetty.exe')
        'README.md','PRIVACY.md','SECURITY.md','THIRD-PARTY-NOTICES.txt'
        'assets/Geist-OFL.txt','assets/OFL.txt'
        (Join-Path $rustRoot 'share/doc/rust/COPYRIGHT-library.html')
    )
    $null=New-Item -ItemType Directory -Path $bundle
    foreach($file in $payload){Copy-Item -LiteralPath $file -Destination $bundle}
    $exe=Join-Path $bundle 'GameJetty.exe'
    & ./installer/build.ps1 -InputDir $bundle -OutputFile $setup -Makensis $compiler -Version $version
    & ./check-binary.ps1 -File $setup
    $files=@($payload|ForEach-Object {Join-Path $bundle (Split-Path -Leaf $_)})
    Compress-Archive -LiteralPath $files -DestinationPath $portable
    $expected=foreach($path in $files){
        [pscustomobject]@{Name=(Split-Path -Leaf $path);Hash=(Get-FileHash -LiteralPath $path).Hash}
    }
    if(Compare-Object $expected @(Get-GJArchiveFiles $portable) -Property Name,Hash){throw 'Portable content mismatch'}
    git archive --format=zip --prefix=GameJetty/ -o $source $commit
    if($LASTEXITCODE -ne 0){throw 'git archive failed'}
    $names=@($tracked|ForEach-Object {"GameJetty/$_"})
    if(Compare-Object $names @((Get-GJArchiveFiles $source).Name)){throw 'Source archive mismatch'}
    Assert-GJClean
    $checksums=foreach($file in $exe,$portable,$setup,$source){
        $relative=[IO.Path]::GetRelativePath($bundle,$file).Replace('\','/')
        (Get-FileHash -LiteralPath $file).Hash.ToLowerInvariant()+'  '+$relative
    }
    $checksums|Set-Content -LiteralPath (Join-Path $bundle 'SHA256SUMS.txt') -Encoding ascii
    "GameJetty v$version | $commit | $($files.Count) portable files | $($names.Count) source files"
    $checksums
} finally {
    Pop-Location
}
