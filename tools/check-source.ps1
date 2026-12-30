#Requires -Version 7.2
# Validate the public tree without reading any Steam profile or opening a window.
[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    $paths = @(git -c core.quotepath=false ls-files --cached --others --exclude-standard)
    if ($LASTEXITCODE -or !$paths.Count) { throw 'Expected a Git checkout.' }
    $rootDocs = @('CONTRIBUTING.md','PERF.md','PRIVACY.md','README.md','README.ru.md','ROADMAP.md','SECURITY.md')
    if ($paths -cmatch '^[^/]+\.[mM][dD]$' | Where-Object { $_ -cnotin $rootDocs }) {
        throw 'Review unlisted documentation in the project root before packaging.'
    }
    $blocked = '\.(json|gjbackup|gjart|vdf|acf|csv|log|dmp|exe|dll|zip|pem|key|pdb|tmp|sqlite|db|bmp|webp|gif|jpe?g)$'
    $photos = @($paths -cmatch '^assets/demo/[a-zA-Z0-9_-]+\.jpg$')
    $private = @($paths -match $blocked | Where-Object { $_ -cnotin $photos -and $_ -cne 'docs/images/accounts.gif' })
    $media = @($paths -match '\.png$' -cnotmatch '^(assets/icon|docs/images/(library|list|banner|badges|download)-(ru|en))\.png$')
    if ($private.Count -or $media.Count -or $photos.Count -ne 72 -or
        ($paths -match '(^|/)\.env') -or ($paths -match '(^|/)(userdata|steamapps|loginusers)(/|$)')) {
        throw 'Unexpected source contents. Review files and demo assets before publishing.'
    }
    $version = (Select-String -Path Cargo.toml -Pattern '^version = "(\d+\.\d+\.\d+)"$').Matches.Groups[1].Value
    if ('LICENSE' -cnotin $paths -or !(Select-String -LiteralPath Cargo.toml -Pattern '^license = "MIT"$') -or
        !(Select-String -LiteralPath LICENSE -SimpleMatch 'Copyright (c) 2026 Waytemlolka')) {throw 'Check project license.'}
    $gif = Get-Item -LiteralPath 'docs/images/accounts.gif'
    if ($gif.Length -gt 3MB -or [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($gif.FullName),0,6) -ne 'GIF89a'){
        throw 'Check the account picker animation.'
    }
    $resource = Get-Content -LiteralPath 'app.rc' -Raw
    foreach ($pattern in @("PRODUCTVERSION $($version.Replace('.',',')),0", "FILEVERSION $($version.Replace('.',',')),0",
                           "VALUE ""ProductVersion"", ""$version""", "VALUE ""FileVersion"", ""$version.0""")) {
        if (!$resource.Contains($pattern)) { throw 'Stale Windows version resource.' }
    }
    $root = (Get-Location).Path
    foreach ($path in $paths) {
        $item = Get-Item -LiteralPath $path -Force
        if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Unexpected filesystem link in source.' }
        if ($path -cne 'LICENSE' -and $path -notmatch '\.(md|rs|cs|ps1|yml|nsi|toml|txt|svg|rc)$') { continue }
        $contents = [IO.File]::ReadAllText($item.FullName)
        if ($contents -match '(?i)[a-z]:[\\/]users[\\/][^\\/\s]+[\\/]|-----BEGIN (RSA |OPENSSH )?PRIVATE KEY-----\r?\n|gh[pousr]_[a-z0-9]{36,}|github_pat_[a-z0-9_]{40,}|steamLoginSecure\s*=\s*[^;\s]+' -or
            ($path -match '\.md$' -and $contents -match '(?<!\d)7656119\d{10}(?!\d)')) {
            throw "Possible private data in source. Review $path without copying its contents to logs."
        }
        if (!$path.EndsWith('.md')) { continue }
        if ($path -in 'README.md','README.ru.md' -and !$contents.Contains("v$version")) {throw 'Update the README version.'}
        foreach ($link in [regex]::Matches($contents,'(?:\]\(|\b(?:src|href)=")([^ )#"]+)')) {
            $href = $link.Groups[1].Value
            if ($href -match '^(https:|mailto:)') { continue }
            $target = [IO.Path]::GetFullPath($href, $item.DirectoryName)
            $relative = [IO.Path]::GetRelativePath($root, $target).Replace('\','/')
            if ($relative -cnotin $paths) { throw "Broken project link in $path ($relative)" }
        }
    }
    "Source checks passed for $($paths.Count) files (v$version)."
} finally { Pop-Location }
