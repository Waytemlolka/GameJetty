# Optional reference-PC budget check for a completed measure.ps1 run.
param(
    [Parameter(Mandatory)][string]$Csv,
    [ValidateRange(1,65536)][double]$WindowMiB=100,
    [ValidateRange(1,65536)][double]$TrayMiB=30,
    [ValidateRange(0.001,100)][double]$CpuPercent=0.5,
    # Older recordings parked the simulated game in the tray. v0.9.0 retains a real window.
    [switch]$LegacyGameInTray
)
$ErrorActionPreference="Stop"

function Get-JettyMedian([object[]]$Values){
    $numbers=@($Values|ForEach-Object{
        # Export-Csv uses the recording PC's local decimal separator.
        $number=[double]::Parse(([string]$_).Replace(',','.'),[Globalization.CultureInfo]::InvariantCulture)
        if(![double]::IsFinite($number) -or $number -lt 0){throw "Invalid metric"}
        $number
    }|Sort-Object)
    $middle=[int][Math]::Floor($numbers.Count/2)
    ($numbers[$middle]+$numbers[$numbers.Count-1-$middle])/2
}
$rows=@(Import-Csv -LiteralPath $Csv)
$games=@($rows.Games|Sort-Object -Unique)
if($games.Count -ne 1 -or $games[0] -notin "300","1000" -or $rows.Count -ne 240){
    throw "Dataset incomplete. Record one full generated library run with 60 samples per stage."
}
$cycles=@(Import-Csv -LiteralPath ([IO.Path]::ChangeExtension($Csv,"cycles.csv")))
if($cycles.Count -ne 10 -or ($cycles.Cycle -join ",") -ne (1..10 -join ",")){
    throw "The 10 restore cycles are incomplete."
}
foreach($stage in 'window','tray','game','after_cycles'){
    $data=@($rows|Where-Object Stage -eq $stage)
    if($data.Count -ne 60 -or ($data.Second -join ",") -ne (1..60 -join ",")){
        throw "$stage is incomplete"
    }
    $memory=Get-JettyMedian $data.PrivateMiB
    $cpu=Get-JettyMedian $data.CpuPercent
    $limit=if($stage -eq "window" -or ($stage -eq "game" -and !$LegacyGameInTray)){$WindowMiB}else{$TrayMiB}
    if($memory -le 0){throw "Missing private working set data"}
    if($memory -gt $limit -or $cpu -ge $CpuPercent){
        throw "$stage budget exceeded ($memory MiB, $cpu% of total CPU)"
    }
}
"GameJetty $($games[0]) games, 4 stages and 10 restores within reference budgets."
