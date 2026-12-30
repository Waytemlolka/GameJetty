# No arguments uses the installed library. Generated libraries never connect to Steam.
# The 'game' stage injects the same park reason used on successful launch.
param(
    [string]$File=(Join-Path (Split-Path -Parent $PSScriptRoot) "target/release/GameJetty.exe"),[string]$Csv="memory.csv",
    [ValidateSet(0,300,1000)][int]$Games=0,[switch]$WindowOnly,
    [ValidateRange(1,600)][int]$Warmup=30,[ValidateRange(2,600)][int]$Samples=60,
    [ValidateRange(250,30000)][int]$SettleMs=6000,[switch]$CheckTray,
    [ValidateRange(0,2147483647)][int]$ObserveId=0,
    [ValidateRange(1,100)][int]$CycleCount=10
)
$ErrorActionPreference="Stop"
Add-Type @"
using System;
using System.Runtime.InteropServices;
public class JettyMetrics {
    [StructLayout(LayoutKind.Sequential)]
    public struct Counters {
        public uint Size, PageFaults;
        public ulong PeakWS, WS, PeakQuotaPaged, QuotaPaged, PeakQuotaNonPaged, QuotaNonPaged,
                     Pagefile, PeakPagefile, PrivateUsage, PrivateWS, SharedCommitUsage;
    }
    [DllImport("psapi.dll")] static extern bool GetProcessMemoryInfo(IntPtr process, out Counters info, int size);
    [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr window);
    [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr window);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32.dll")] public static extern bool IsWindow(IntPtr window);
    public static Counters Read(IntPtr process) {
        Counters result;
        if(!GetProcessMemoryInfo(process,out result,Marshal.SizeOf(typeof(Counters))) || result.PrivateWS==0)
            throw new Exception("PROCESS_MEMORY_COUNTERS_EX2 is unavailable");
        return result;
    }
}
"@
$benchmark=$Games -and !$WindowOnly
if($CheckTray -and !$benchmark){throw "CheckTray requires a generated benchmark library"}
if($ObserveId) {
    if($Games -or $WindowOnly -or $CheckTray){throw "Observation cannot control an existing instance"}
    $p=Get-Process -Id $ObserveId
    if($p.ProcessName -ne "GameJetty" -or $p.Path -ne (Resolve-Path $File).Path) {
        throw "Expected a running copy of the exact GameJetty EXE supplied with -File"
    }
} elseif($benchmark) {
    $psi=[Diagnostics.ProcessStartInfo]::new((Resolve-Path $File).Path)
    $psi.Arguments="--demo --games=$Games --measure"
    $psi.UseShellExecute=$false
    $psi.RedirectStandardInput=$true
    $psi.RedirectStandardOutput=$true
    $psi.CreateNoWindow=$true
    $psi.WindowStyle=[Diagnostics.ProcessWindowStyle]::Hidden
    $p=[Diagnostics.Process]::Start($psi)
} else {
    $opts=@{FilePath=(Resolve-Path $File).Path;PassThru=$true;WindowStyle="Hidden"}
    if($Games) {$opts.ArgumentList=@("--demo","--games=$Games")}else{$opts.ArgumentList="--inspect-library"}
    $p=Start-Process @opts
}

[IntPtr]$script:JettyWindow=0
function Invoke-JettyTransition([string]$Command,[string]$Expected) {
    $watch=[Diagnostics.Stopwatch]::StartNew()
    $oldWindow=[IntPtr]$script:JettyWindow
    if($Command){Write-Verbose "Requesting $Command";$p.StandardInput.WriteLine($Command);$p.StandardInput.Flush()}
    $response=$p.StandardOutput.ReadLineAsync()
    if(!$response.Wait(15000)){throw "No response within 15 s after '$Command' while waiting for $Expected"}
    if($response.Result -eq 'tray-unavailable'){throw 'Windows could not create the tray icon'}
    if($response.Result -ne $Expected){throw "Unexpected state after '$Command', expected $Expected"}
    do {
        $p.Refresh()
        if($p.HasExited){throw "Unexpected exit in $Expected"}
        $seen=$p.MainWindowTitle.StartsWith("GameJetty")
        # A minimized HWND can stop being the .NET main window. Keep the last
        # actual GameJetty HWND, rather than picking a graphics helper window.
        if($Expected -eq "visible" -and $seen -and ![JettyMetrics]::IsIconic($p.MainWindowHandle)){
            $script:JettyWindow=$p.MainWindowHandle
            return $watch.ElapsedMilliseconds
        }
        if($Expected -eq "minimized" -and [JettyMetrics]::IsIconic($oldWindow) -and [JettyMetrics]::IsWindowVisible($oldWindow)){
            return $watch.ElapsedMilliseconds
        }
        if($Expected -eq "parked" -and !$seen -and ![JettyMetrics]::IsWindowVisible($oldWindow)){return $watch.ElapsedMilliseconds}
        Start-Sleep -Milliseconds 25
    }while($watch.ElapsedMilliseconds -lt 16000)
    throw "GameJetty did not reach $Expected after $Command"
}
function Get-JettySample([string]$Stage) {
    Start-Sleep -Seconds $Warmup
    $p.Refresh()
    $timer=[Diagnostics.Stopwatch]::StartNew()
    $before=$p.TotalProcessorTime.TotalMilliseconds
    $last=0
    foreach($i in 1..$Samples){
        Start-Sleep -Milliseconds ([math]::Max(1,1000*$i-$timer.ElapsedMilliseconds))
        $p.Refresh()
        if($p.HasExited){throw "Unexpected exit"}
        if($Stage -ne 'game' -and (($Stage -eq 'window') -ne $p.MainWindowTitle.StartsWith("GameJetty"))){throw "Unexpected visibility during $Stage"}
        if($Stage -eq 'game' -and ![JettyMetrics]::IsIconic($script:JettyWindow)){throw 'Expected minimized window during simulation'}
        $now=$timer.Elapsed.TotalMilliseconds
        $after=$p.TotalProcessorTime.TotalMilliseconds
        $mem=[JettyMetrics]::Read($p.Handle)
        [pscustomobject]@{
            Stage=$Stage
            Games=$Games
            Second=$i
            PrivateMiB=[math]::Round($mem.PrivateWS/1MB,3)
            WorkingSetMiB=[math]::Round($mem.WS/1MB,3)
            CpuPercent=[math]::Round(100*($after-$before)/(($now-$last)*$cores),5)
        }
        $last=$now
        $before=$after
    }
}
function Write-JettyStats($Data) {
    "Stage $($Data[0].Stage), $($Data.Count) samples"
    foreach($key in 'PrivateMiB','WorkingSetMiB','CpuPercent'){
        $sorted=@($Data.$key|Sort-Object)
        $middle=[int][Math]::Floor($sorted.Count/2)
        $median=($sorted[$middle]+$sorted[$sorted.Count-1-$middle])/2
        "$key median=$median max=$($sorted[-1]) mean=$([math]::Round(($sorted|Measure-Object -Average).Average,5))"
    }
}
try {
    if($benchmark){[void](Invoke-JettyTransition "" visible)}
    if($CheckTray){
        [void](Invoke-JettyTransition minimize minimized)
        [void](Invoke-JettyTransition restore visible)
        $first=$script:JettyWindow
        foreach($round in 1..3){
            [void](Invoke-JettyTransition tray parked)
            if(![JettyMetrics]::IsWindow($first)){throw 'Quick restore lost the graphics window'}
            [void](Invoke-JettyTransition restore visible)
            if($first -ne $script:JettyWindow){throw 'Quick restore created another graphics window'}
        }
        [void](Invoke-JettyTransition game minimized)
        [void](Invoke-JettyTransition restore visible)
        [void](Invoke-JettyTransition tray parked)
        $timer=[Diagnostics.Stopwatch]::StartNew()
        while([JettyMetrics]::IsWindow($first) -and $timer.ElapsedMilliseconds -lt 10000){
            Start-Sleep -Milliseconds 80
        }
        if([JettyMetrics]::IsWindow($first)){throw 'The idle tray kept the graphics window'}
        [void](Invoke-JettyTransition restore visible)
        [void](Invoke-JettyTransition tray parked)
        $trayChecked=$true
        return
    }
    if(!$ObserveId){Start-Sleep -Seconds 2}
    $p.Refresh()
    $cores=[Environment]::ProcessorCount
    "Windows $([Environment]::OSVersion.Version), $cores logical CPUs, $([JettyMetrics]::GetDpiForWindow($p.MainWindowHandle)) DPI"
    [void][JettyMetrics]::Read($p.Handle)
    $initial=if($ObserveId -and !$p.MainWindowTitle.StartsWith("GameJetty")){"tray"}else{"window"}
    $rows=@(Get-JettySample $initial)
    Write-JettyStats $rows
    $rows | Export-Csv -LiteralPath $Csv
    if($benchmark){
        foreach($stage in 'tray','game'){
            $expected=if($stage -eq "game"){"minimized"}else{"parked"}
            [void](Invoke-JettyTransition $stage $expected)
            $rows=@(Get-JettySample $stage)
            Write-JettyStats $rows
            $rows|Export-Csv -LiteralPath $Csv -Append
            [void](Invoke-JettyTransition restore visible)
            Start-Sleep -Milliseconds $SettleMs
        }
        $cycles=foreach($index in 1..$CycleCount){
            $original=$script:JettyWindow
            $hide=Invoke-JettyTransition tray parked
            Start-Sleep -Milliseconds $SettleMs
            $parked=[JettyMetrics]::Read($p.Handle)
            $kept=[JettyMetrics]::IsWindow($original)
            $restore=Invoke-JettyTransition restore visible
            Start-Sleep -Milliseconds $SettleMs
            $shown=[JettyMetrics]::Read($p.Handle)
            $p.Refresh()
            [pscustomobject]@{
                Cycle=$index; HideMs=$hide; RestoreMs=$restore
                TrayMiB=[math]::Round($parked.PrivateWS/1MB,3)
                WindowMiB=[math]::Round($shown.PrivateWS/1MB,3)
                Reused=$kept -and $script:JettyWindow -eq $original
                Handles=$p.HandleCount
            }
        }
        $cycles | Export-Csv -LiteralPath ([IO.Path]::ChangeExtension($Csv,"cycles.csv"))
        $cycles|Format-Table -AutoSize
        [void](Invoke-JettyTransition tray parked)
        $rows=@(Get-JettySample after_cycles)
        Write-JettyStats $rows
        $rows|Export-Csv -LiteralPath $Csv -Append
    }
}finally{
    if(!$ObserveId -and !$p.HasExited){
        if($benchmark){$p.StandardInput.WriteLine("exit");$p.StandardInput.Flush();$p.StandardInput.Close()}else{[void]$p.CloseMainWindow()}
        if(!$p.WaitForExit(10000)){throw "Test process $($p.Id) did not exit in time"}
    }
    if($CheckTray){
        if($p.ExitCode -ne 0){throw "Tray smoke test failed with code $($p.ExitCode)"}
        if($trayChecked){"Tray, fast restore, delayed release, cold restore, taskbar minimize, simulated game and exit OK"}
    }
    $p.Dispose()
}
