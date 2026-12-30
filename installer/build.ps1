#Requires -Version 7.0
# Build the per-user Windows package. The optional test ID isolates all three
# destinations at compile time. No command-line destination is accepted at run time.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$InputDir,
    [Parameter(Mandatory)][string]$OutputFile,
    [string]$Makensis='makensis.exe',
    [Parameter(Mandatory)][ValidatePattern('^\d{1,4}\.\d{1,4}\.\d{1,4}$')][string]$Version,
    [ValidatePattern('^[0-9a-f]{32}$')][string]$TestId
)
$ErrorActionPreference='Stop'
$root=(Resolve-Path -LiteralPath $InputDir).Path
$out=$ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputFile)
if ([IO.Path]::GetExtension($out) -ine '.exe' -or (Test-Path -LiteralPath $out)) {
    throw 'Output must be a new .exe path.'
}
$compiler=(Get-Command -Name $Makensis -CommandType Application -ErrorAction Stop | Select-Object -First 1).Source
$files='GameJetty.exe','README.md','README.ru.md','LICENSE','PRIVACY.md','SECURITY.md','THIRD-PARTY-NOTICES.txt','Geist-OFL.txt','OFL.txt','COPYRIGHT-library.html'
foreach($name in $files){
    $item=Get-Item -LiteralPath (Join-Path $root $name)
    if($item.PSIsContainer -or $item.Length -lt 1 -or $item.Attributes -band [IO.FileAttributes]::ReparsePoint){
        throw "Expected a regular, nonempty file ($name)"
    }
}
$binary=(Get-Item -LiteralPath (Join-Path $root 'GameJetty.exe')).VersionInfo
if ($binary.ProductName -ne 'GameJetty' -or $binary.ProductVersion -ne $Version) {
    throw 'Payload and installer versions must match.'
}
$flags=@('/V2','/WX','/NOCONFIG','/INPUTCHARSET','UTF8',"/DVERSION=$Version","/DPAYLOAD=$root","/DOUTPUT=$out")
if($TestId){
    $isolated=Join-Path ([IO.Path]::GetTempPath()) "GameJettyQA-$TestId"
    if(!(Test-Path -LiteralPath (Join-Path $isolated 'qa.marker') -PathType Leaf)){
        throw 'Missing test marker.'
    }
    $flags+="/DTESTID=$TestId"
    $flags+="/DTESTROOT=$isolated"
}
if($flags -match '["$\r\n]'){ throw 'Unsupported special character in compiler path.' }
& $compiler @flags (Join-Path $PSScriptRoot 'GameJetty.nsi')
if($LASTEXITCODE -ne 0 -or !(Test-Path -LiteralPath $out -PathType Leaf)){
    throw "makensis failed with exit code $LASTEXITCODE"
}
"NSIS $Version | $([IO.Path]::GetFileName($out)) | $((Get-Item -LiteralPath $out).Length) bytes"
