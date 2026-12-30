# PowerShell 7. Check the distributable without echoing any matching content.
param([Parameter(Mandatory)][string]$File)
$ErrorActionPreference = 'Stop'
$bytes = [IO.File]::ReadAllBytes((Resolve-Path -LiteralPath $File).Path)
$raw = [Text.Encoding]::Latin1.GetString($bytes).ToLowerInvariant()
$checks = [ordered]@{
    'local path' = @(':\users\', ':/users/', '\.cargo\registry\src\', '/.cargo/registry/src/', $env:USERPROFILE, (Split-Path -Parent $PSScriptRoot))
    'Steam credentials' = @('steamLoginSecure', 'steamRememberLogin', 'steamMachineAuth', 'access_token=', 'refresh_token=')
    'private key' = @('-----BEGIN PRIVATE KEY-----', '-----BEGIN RSA PRIVATE KEY-----', '-----BEGIN OPENSSH PRIVATE KEY-----')
    'profile files' = @('loginusers.vdf" {', 'steam-7656119', '"PersonaName"' + [char]9)
}
$issues = foreach ($group in $checks.Keys) {
    foreach ($pattern in $checks[$group]) {
        if ([string]::IsNullOrWhiteSpace($pattern)) { continue }
        foreach ($codec in @([Text.Encoding]::UTF8, [Text.Encoding]::Unicode)) {
            $needle = [Text.Encoding]::Latin1.GetString($codec.GetBytes($pattern)).ToLowerInvariant()
            if ($raw.Contains($needle)) { $group; break }
        }
    }
}
if ($issues) {throw "Distributable contains a blocked marker ($($issues | Sort-Object -Unique))."}
"Release binary privacy markers OK ($($bytes.Length) bytes)"
