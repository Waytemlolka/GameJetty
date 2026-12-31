#Requires -Version 7.0
# No real installation, Steam invocation, shortcuts, profiles or uninstall keys.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$InputDir,
    [Parameter(Mandatory)][string]$PreviousExe,
    [string]$Makensis='makensis.exe',
    [Parameter(Mandatory)][string]$Version,
    [switch]$CheckApp
)
$ErrorActionPreference='Stop'
$root=(Resolve-Path -LiteralPath $InputDir).Path
$previous=(Get-Item -LiteralPath $PreviousExe)
$previousVersion=$previous.VersionInfo.ProductVersion
if ([version]$previousVersion -ge [version]$Version) {throw 'Expected an earlier release.'}
$tag=[guid]::NewGuid().ToString('N')
$testRoot=Join-Path ([IO.Path]::GetTempPath()) "GameJettyQA-$tag"
$key="HKCU:\Software\GameJettyQA-$tag"
$base=Join-Path $testRoot 'Local'
$app=Join-Path $base 'Programs\GameJetty'
$start=Join-Path $testRoot 'Start'
$link=Join-Path $start 'GameJetty.lnk'
$old=Join-Path $testRoot 'previous'
$before=Join-Path $testRoot 'GameJetty-before.exe'
$after=Join-Path $testRoot 'GameJetty-after.exe'
$marker=Join-Path $testRoot 'qa.marker'
$exe=Join-Path $app 'GameJetty.exe'
$uninstall=Join-Path $app 'Uninstall.exe'
$demo=Join-Path $base 'GameJetty'
$settings=Join-Path $demo 'settings.json'
$other=Join-Path $app 'private.txt'
$blocked=Join-Path $app 'README.md'
$backup=Join-Path $testRoot 'backup.dat'
$fake=Join-Path $testRoot 'wrong'
$manifest='GameJetty.exe','README.md','README.ru.md','LICENSE','PRIVACY.md','SECURITY.md','THIRD-PARTY-NOTICES.txt','Geist-OFL.txt','OFL.txt','COPYRIGHT-library.html'
if((Test-Path -LiteralPath $testRoot) -or (Test-Path -LiteralPath $key)){throw 'Unexpected QA collision'}
$null=New-Item -ItemType Directory -Path $testRoot
Set-Content -LiteralPath $marker -Value $tag
function Assert-GJFixture {
    if((Get-Content -LiteralPath $marker -Raw).Trim() -ne $tag -or (Get-Item -LiteralPath $testRoot).LinkType){
        throw 'Lost ownership of fixture'
    }
}
# Exercise the exact installed EXE with empty application data. This opt-in
# smoke test reads installed Steam metadata, with client commands disabled.
function Test-GJFirstStart {
    Assert-GJFixture
    $sandbox=Join-Path $testRoot 'fresh'
    $null=New-Item -ItemType Directory -Path $sandbox
    $startInfo=[Diagnostics.ProcessStartInfo]::new($exe)
    $startInfo.UseShellExecute=$false
    $startInfo.WorkingDirectory=$app
    $startInfo.ArgumentList.Add('--inspect-library')
    $startInfo.Environment['LOCALAPPDATA']=$sandbox
    $process=[Diagnostics.Process]::Start($startInfo)
    try {
        $limit=[DateTime]::UtcNow.AddSeconds(25)
        do {
            Start-Sleep -Milliseconds 150
            $process.Refresh()
            if($process.HasExited){throw 'Installed application exited on startup'}
            if([DateTime]::UtcNow -gt $limit){throw 'Installed application startup timed out'}
        } until($process.MainWindowTitle -eq 'GameJetty')
        Start-Sleep -Seconds 2
        if(!$process.Responding -or !$process.CloseMainWindow() -or
           !$process.WaitForExit(10000) -or $process.ExitCode -ne 0){
            throw 'Installed application failed to respond or exit'
        }
        if(Test-Path -LiteralPath (Join-Path $sandbox 'GameJetty')){
            throw 'Read-only first run created user data'
        }
        'PASS | first window on empty LOCALAPPDATA, --inspect-library, clean exit'
    } finally {
        if(!$process.HasExited){$null=$process.CloseMainWindow()}
        $process.Dispose()
    }
    Remove-GJSandbox $sandbox
}
function Invoke-GJInstaller([string]$Path,[switch]$ExpectFailure,[string]$UpdateFrom) {
    Assert-GJFixture
    if($Path -notin @($before,$after,$uninstall)){throw 'Unexpected executable'}
    $arguments=if($Path -eq $uninstall){'/S'}else{"/S /D=$fake"}
    if ($UpdateFrom) {
        # A parent that already exited must still require the exact, registered base.
        $arguments="/S /GJUPDATE=$UpdateFrom /GJPID=2147483644"
    }
    $code=(Start-Process -FilePath $Path -WindowStyle Hidden -ArgumentList $arguments -PassThru -Wait).ExitCode
    if($Path -ne $uninstall -and ($ExpectFailure.IsPresent -eq ($code -eq 0))){
        throw "Unexpected installer status $code"
    }
    if(Test-Path -LiteralPath $fake){throw 'Custom installation path accepted'}
    if((Get-Content -LiteralPath $settings -Raw).Trim() -ne '{"example":42}'){throw 'Changed application data'}
}
function Test-GJUpdate {
    Assert-GJFixture
    $sandbox=Join-Path $testRoot 'handoff'
    $null=New-Item -ItemType Directory -Path $sandbox
    $token=Join-Path $testRoot 'qa.launch'
    $oldProcess=$newProcess=$wizard=$null
    try {
        # Use the old application's own PID, empty settings and read-only mode.
        $info=[Diagnostics.ProcessStartInfo]::new($exe)
        $info.UseShellExecute=$false
        $info.WorkingDirectory=$app
        $info.ArgumentList.Add('--inspect-library')
        $info.Environment['LOCALAPPDATA']=$sandbox
        $oldProcess=[Diagnostics.Process]::Start($info)
        $limit=[DateTime]::UtcNow.AddSeconds(25)
        do {
            Start-Sleep -Milliseconds 150
            $oldProcess.Refresh()
            if($oldProcess.HasExited -or [DateTime]::UtcNow -gt $limit){throw 'Old version did not start'}
        } until($oldProcess.MainWindowTitle -eq 'GameJetty')
        Set-Content -LiteralPath $token -Value $tag
        $info=[Diagnostics.ProcessStartInfo]::new($after)
        $info.UseShellExecute=$false
        $info.WorkingDirectory=$testRoot
        $info.WindowStyle=[Diagnostics.ProcessWindowStyle]::Hidden
        $info.Environment['LOCALAPPDATA']=$sandbox
        foreach($argument in '/S',"/GJUPDATE=$previousVersion","/GJPID=$($oldProcess.Id)"){
            $info.ArgumentList.Add($argument)
        }
        $wizard=[Diagnostics.Process]::Start($info)
        if ($wizard.WaitForExit(1300) -or (Get-ItemPropertyValue $key DisplayVersion) -ne $previousVersion){
            throw 'Update did not wait for the caller'
        }
        if(!$oldProcess.CloseMainWindow() -or !$oldProcess.WaitForExit(10000) -or $oldProcess.ExitCode -ne 0){
            throw 'Old application did not close normally'
        }
        if(!$wizard.WaitForExit(30000) -or $wizard.ExitCode -ne 0) {throw 'Update failed'}
        $limit=[DateTime]::UtcNow.AddSeconds(25)
        do {
            Start-Sleep -Milliseconds 150
            $newProcess=Get-Process GameJetty -ErrorAction SilentlyContinue | Where-Object Path -eq $exe | Select-Object -First 1
            if([DateTime]::UtcNow -gt $limit){throw 'No relaunched window'}
        } until($newProcess.MainWindowTitle -eq 'GameJetty')
        $null=$newProcess.Handle
        if ($newProcess.Path -ne $exe -or $newProcess.Id -eq $oldProcess.Id -or !$newProcess.Responding -or
            !$newProcess.CloseMainWindow() -or !$newProcess.WaitForExit(10000) -or $newProcess.ExitCode -ne 0){
            throw 'Relaunched application failed'
        }
        if((Get-Content -LiteralPath $settings -Raw).Trim() -ne '{"example":42}' -or
           (Test-Path -LiteralPath (Join-Path $sandbox 'GameJetty'))){throw 'Update changed user data'}
        'PASS | in-app update, wait for real caller, normal exit, verified relaunch'
    } finally {
        foreach ($process in $oldProcess,$newProcess){
            if($process -and !$process.HasExited){$null=$process.CloseMainWindow()}
        }
        Remove-GJFixtureEntry $token
        Remove-GJSandbox $sandbox
    }
}
function Assert-GJInstall([string]$Source,[string]$ExpectedVersion) {
    $record=Get-ItemProperty -LiteralPath $key
    if($record.InstallLocation -ne $app -or $record.DisplayVersion -ne $ExpectedVersion -or
       $record.UninstallString -ne ('"'+$uninstall+'"') -or !(Test-Path -LiteralPath $uninstall -PathType Leaf)){
        throw 'Invalid uninstall registration'
    }
    foreach($name in $manifest){
        if(!$record."File.$name"){throw "Missing receipt for $name"}
        if((Get-FileHash -LiteralPath (Join-Path $app $name)).Hash -ne (Get-FileHash -LiteralPath (Join-Path $Source $name)).Hash){
            throw "Incorrect data for $name"
        }
    }
    if(!(Test-Path -LiteralPath $link -PathType Leaf)){throw 'Missing test shortcut'}
    $shell=New-Object -ComObject WScript.Shell
    if($shell.CreateShortcut($link).TargetPath -ne $exe){throw 'Incorrect shortcut target'}
    if((Get-ChildItem -LiteralPath $app -Force -Filter '.gj-*')){throw 'Stage files left behind'}
}
function Remove-GJSandbox([string]$Path) {
    # Windows Shell may initialize these empty directories on first launch.
    foreach($name in 'Microsoft\Windows\Caches','Microsoft\Windows','Microsoft'){
        Remove-GJFixtureEntry (Join-Path $Path $name)
    }
    Remove-GJFixtureEntry $Path
}
function Remove-GJFixtureEntry([string]$Path){
    Assert-GJFixture
    $absolute=[IO.Path]::GetFullPath($Path)
    if(!$absolute.StartsWith("$testRoot\",[StringComparison]::OrdinalIgnoreCase)){throw 'Unexpected path'}
    if(Test-Path -LiteralPath $absolute){
        $item=Get-Item -LiteralPath $absolute -Force
        if($item.LinkType){throw 'Refusing to clean up a linked item'}
        if($item.PSIsContainer -and (Get-ChildItem -LiteralPath $absolute -Force)){throw 'Unexpected file in test directory'}
        Remove-Item -LiteralPath $absolute
    }
}
try {
    $null=New-Item -ItemType Directory -Path $old,$demo,(Split-Path -Parent $app)
    Set-Content -LiteralPath $settings -Value '{"example":42}'
    foreach($name in $manifest){
        if($name -eq 'GameJetty.exe'){Copy-Item -LiteralPath $previous.FullName -Destination $old}
        else {Set-Content -LiteralPath (Join-Path $old $name) -Value 'Previous test document'}
    }
    & "$PSScriptRoot/build.ps1" -InputDir $old -OutputFile $before -Makensis $Makensis -Version $previousVersion -TestId $tag
    & "$PSScriptRoot/build.ps1" -InputDir $root -OutputFile $after -Makensis $Makensis -Version $Version -TestId $tag

    # A second setup must leave the active transaction alone.
    $mutex=[Threading.Mutex]::new($false,"Local\GameJetty.QA.$tag")
    try {Invoke-GJInstaller $before -ExpectFailure} finally {$mutex.Dispose()}
    if(Test-Path -LiteralPath $key){throw 'Concurrent setup was allowed'}
    Invoke-GJInstaller $after -ExpectFailure -UpdateFrom $previousVersion
    if(Test-Path -LiteralPath $key){throw 'Updater performed a clean installation'}
    # A redirected directory must never receive the payload.
    $null=New-Item -ItemType Junction -Path $app -Target $demo
    Invoke-GJInstaller $before -ExpectFailure
    if((Get-Item -LiteralPath $app).LinkType -ne 'Junction' -or @(Get-ChildItem -LiteralPath $demo).Count -ne 1){
        throw 'Junction test failed'
    }
    Remove-Item -LiteralPath $app
    $null=New-Item -ItemType Directory -Path $app
    Set-Content -LiteralPath $blocked -Value 'unowned'
    Invoke-GJInstaller $before -ExpectFailure
    if((Get-Content -LiteralPath $blocked -Raw).Trim() -ne 'unowned' -or (Test-Path -LiteralPath $key)){throw 'Foreign file replaced'}
    Remove-GJFixtureEntry $blocked

    # A late error on a clean install must remove the new receipt as well as payloads.
    $later=Join-Path $testRoot 'fail-after-register'
    Set-Content -LiteralPath $later -Value $tag
    Invoke-GJInstaller $after -ExpectFailure
    if((Test-Path -LiteralPath $key) -or (Test-Path -LiteralPath $link) -or
       (Get-ChildItem -LiteralPath $app -Force)){throw 'Failed install left application files or registration'}
    Remove-GJFixtureEntry $later

    Invoke-GJInstaller $before
    Assert-GJInstall $old $previousVersion
    Invoke-GJInstaller $after -ExpectFailure -UpdateFrom $Version
    Invoke-GJInstaller $before -ExpectFailure -UpdateFrom $previousVersion
    Assert-GJInstall $old $previousVersion
    # The interactive Finish button must only launch the executable whose
    # identity was just recorded. Exercise its check without launching the app.
    $changed=Join-Path $testRoot 'simulate-changed-launch-target'
    Set-Content -LiteralPath $changed -Value $tag
    Invoke-GJInstaller $after -ExpectFailure
    Assert-GJInstall $old $previousVersion
    Remove-GJFixtureEntry $changed
    Set-Content -LiteralPath $later -Value $tag
    Invoke-GJInstaller $after -ExpectFailure
    Assert-GJInstall $old $previousVersion
    Remove-GJFixtureEntry $later
    Set-Content -LiteralPath $other -Value 'retain'
    $lock=[IO.File]::Open($exe,[IO.FileMode]::Open,[IO.FileAccess]::Read,[IO.FileShare]::Read)
    try {Invoke-GJInstaller $after -ExpectFailure} finally {$lock.Dispose()}
    Assert-GJInstall $old $previousVersion

    # Replacing a managed document must prevent both update and uninstallation.
    Move-Item -LiteralPath $blocked -Destination $backup
    $null=New-Item -ItemType HardLink -Path $blocked -Target $settings
    Invoke-GJInstaller $after -ExpectFailure
    if((Get-Item -LiteralPath $blocked).LinkType -ne 'HardLink'){throw 'Hard link test failed'}
    Remove-Item -LiteralPath $blocked
    Set-Content -LiteralPath $blocked -Value 'replacement'
    Invoke-GJInstaller $after -ExpectFailure
    Invoke-GJInstaller $uninstall -ExpectFailure
    if((Get-Content -LiteralPath $blocked -Raw).Trim() -ne 'replacement' -or !(Test-Path -LiteralPath $exe)){throw 'Removal changed foreign file'}
    Remove-GJFixtureEntry $blocked
    Move-Item -LiteralPath $backup -Destination $blocked
    Assert-GJInstall $old $previousVersion

    # Releases before MIT shipped without LICENSE. A failed upgrade must not
    # leave the new document or its receipt in the old installation.
    $licensePath=Join-Path $app 'LICENSE'
    Remove-GJFixtureEntry $licensePath
    Remove-ItemProperty -LiteralPath $key -Name 'File.LICENSE'
    Set-Content -LiteralPath $later -Value $tag
    Invoke-GJInstaller $after -ExpectFailure
    if((Test-Path -LiteralPath $licensePath) -or
       (Get-Item -LiteralPath $key).GetValueNames() -contains 'File.LICENSE'){
        throw 'Rollback added a license to the previous version'
    }
    Remove-GJFixtureEntry $later
    if($CheckApp){Test-GJUpdate}else{Invoke-GJInstaller $after -UpdateFrom $previousVersion}
    Assert-GJInstall $root $Version
    Invoke-GJInstaller $before -ExpectFailure -UpdateFrom $Version
    Assert-GJInstall $root $Version
    Invoke-GJInstaller $after
    Assert-GJInstall $root $Version
    Invoke-GJInstaller $uninstall
    if((Test-Path -LiteralPath $key) -or (Test-Path -LiteralPath $link) -or
       (Get-Content -LiteralPath $other -Raw).Trim() -ne 'retain' -or @(Get-ChildItem -LiteralPath $app -Force).Count -ne 1){
        throw 'Uninstall left files or removed unrelated data'
    }
    Remove-GJFixtureEntry $other
    Invoke-GJInstaller $after
    Assert-GJInstall $root $Version
    if($CheckApp){Test-GJFirstStart}
    Invoke-GJInstaller $uninstall
    if((Test-Path -LiteralPath $app) -or (Test-Path -LiteralPath $key) -or (Test-Path -LiteralPath $link)){throw 'Fresh uninstall left files'}
    "PASS | isolated NSIS $previousVersion -> $Version | $($manifest.Count) payload hashes, clean and upgrade rollback, launch target validation, shortcut, uninstall record, reinstall, uninstall, data retention, mutex, path override, lock, junction, hard link, substitution"
} catch {
    Write-Warning "Inspect test fixture $testRoot and $key"
    throw
}
foreach($name in $manifest){ Remove-GJFixtureEntry (Join-Path $old $name) }
foreach($entry in $before,$after,$old,$start,$settings,$demo,(Split-Path -Parent $app),$base){Remove-GJFixtureEntry $entry}
Assert-GJFixture
Remove-Item -LiteralPath $marker
if(!(Get-ChildItem -LiteralPath $testRoot -Force)){Remove-Item -LiteralPath $testRoot}
