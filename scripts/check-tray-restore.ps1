# Starts a separate read-only instance. Only the two processes created here are controlled.
param([Parameter(Mandatory)][string]$File)
$ErrorActionPreference = 'Stop'
if (Get-Process -Name GameJetty -ErrorAction SilentlyContinue) { throw 'Close GameJetty before the tray test' }
$path = (Resolve-Path -LiteralPath $File).Path
if ([IO.Path]::GetFileName($path) -ne 'GameJetty.exe') { throw 'Expected a GameJetty build' }
$start = [Diagnostics.ProcessStartInfo]::new($path)
$start.UseShellExecute = $false
$start.WindowStyle = [Diagnostics.ProcessWindowStyle]::Hidden
$start.Arguments = '--inspect-library --login-tray'
$app = [Diagnostics.Process]::Start($start)
$second = $null
try {
    Start-Sleep -Seconds 6
    $app.Refresh()
    # A compositor helper can own a nonzero window handle without a title.
    if ($app.HasExited -or $app.MainWindowTitle -eq 'GameJetty') { throw 'Expected a tray-only startup' }
    $start.Arguments = '--inspect-library'
    $watch = [Diagnostics.Stopwatch]::StartNew()
    $second = [Diagnostics.Process]::Start($start)
    if (!$second.WaitForExit(12000) -or $second.ExitCode -ne 0) { throw 'Activation process failed' }
    do {
        Start-Sleep -Milliseconds 100
        $app.Refresh()
    } while (!$app.HasExited -and $app.MainWindowTitle -ne 'GameJetty' -and $watch.ElapsedMilliseconds -lt 20000)
    if ($app.HasExited -or $app.MainWindowTitle -ne 'GameJetty' -or !$app.Responding) {
        throw 'Second launch did not restore the original library window'
    }
    "PASS | Tray startup and activation of original library window in $($watch.ElapsedMilliseconds) ms"
    if (!$app.CloseMainWindow() -or !$app.WaitForExit(15000) -or $app.ExitCode -ne 0) { throw 'Read-only window failed to close' }
} finally {
    foreach ($child in $second, $app) {
        if ($child -and !$child.HasExited -and $child.Path -eq $path) {
            if (!$child.CloseMainWindow() -or !$child.WaitForExit(5000)) { Stop-Process -InputObject $child }
        }
        if ($child) { $child.Dispose() }
    }
}
