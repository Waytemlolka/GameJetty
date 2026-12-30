#Requires -Version 7.2
# Compile only after the final Setup.exe has been produced. This script never runs the installer.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Setup,
    [Parameter(Mandatory)][string]$OutputFile,
    [Parameter(Mandatory)][ValidatePattern('^[0-9]+\.[0-9]+\.[0-9]+$')][string]$Version
)
$ErrorActionPreference='Stop'
$compiler=Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
$source=Join-Path $PSScriptRoot 'SetupAssistant.cs'
$icon=(Resolve-Path -LiteralPath "$PSScriptRoot/../../assets/icon.ico").Path
$out=$ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputFile)
if ((Split-Path -Leaf $Setup) -cne "GameJetty-v$Version-Setup.exe" -or
    (Split-Path -Leaf $out) -cne "GameJetty-v$Version-Setup-Check.exe" -or
    (Test-Path -LiteralPath $out)) {throw 'Check input and output names. The helper will not overwrite an existing file.'}
$hash=(Get-FileHash -LiteralPath $Setup -Algorithm SHA256).Hash
if ($hash -cnotmatch '^[0-9A-F]{64}$') {throw 'Missing setup digest.'}
$release=Join-Path ([IO.Path]::GetTempPath()) ('gj-release-'+[guid]::NewGuid().ToString('N')+'.cs')
try {
    [IO.File]::WriteAllText($release,@"
[assembly: System.Reflection.AssemblyVersion("$Version.0")]
[assembly: System.Reflection.AssemblyFileVersion("$Version.0")]
[assembly: System.Reflection.AssemblyInformationalVersion("$Version")]
internal static class Release {
    internal const string Version = "$Version";
    internal const string Sha256 = "$hash";
}
"@)
    $flags=@('/noconfig','/nologo','/target:winexe','/platform:x64','/optimize+','/warnaserror+','/codepage:65001',
        '/reference:System.dll','/reference:System.Windows.Forms.dll',"/win32icon:$icon","/out:$out")
    & $compiler @flags $release $source
    if ($LASTEXITCODE -ne 0 -or !(Test-Path -LiteralPath $out -PathType Leaf)) {
        throw 'Error building the setup assistant.'
    }
    "Setup assistant v$Version | $((Get-Item -LiteralPath $out).Length) bytes"
} finally {
    if (Test-Path -LiteralPath $release) {Remove-Item -LiteralPath $release}
}
