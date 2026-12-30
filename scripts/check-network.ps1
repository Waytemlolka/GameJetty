# Sample only the indicated local GameJetty process. No change to network configuration.
param(
    [Parameter(Mandatory)][int]$ProcessId,
    [ValidateRange(1,600)][int]$Seconds=15
)
$ErrorActionPreference='Stop'
$process=Get-Process -Id $ProcessId
if ($process.ProcessName -ne 'GameJetty') {throw 'Expected GameJetty'}
$count=0
$tcp=0
$udp=0
$timer=[Diagnostics.Stopwatch]::StartNew()
while($timer.Elapsed.TotalSeconds -lt $Seconds) {
    if ($process.HasExited){throw "The selected GameJetty process exited"}
    $tcp+=@(Get-CimInstance -Namespace root/StandardCimv2 -ClassName MSFT_NetTCPConnection -Filter "OwningProcess = $ProcessId").Count
    $udp+=@(Get-CimInstance -Namespace root/StandardCimv2 -ClassName MSFT_NetUDPEndpoint -Filter "OwningProcess = $ProcessId").Count
    $count++
    Start-Sleep -Milliseconds 125
}
"Network samples=$count seconds=$Seconds TCP=$tcp UDP=$udp"
if($tcp -or $udp){throw 'Unexpected endpoint on the indicated process'}
