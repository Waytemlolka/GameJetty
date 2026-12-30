#Requires -Version 7.2
# A data file stands in for Setup. Both user confirmation and process start are test doubles.
$ErrorActionPreference='Stop'
$dir=Join-Path ([IO.Path]::GetTempPath()) ('gj-check-'+[guid]::NewGuid().ToString('N'))
$null=New-Item -ItemType Directory -Path $dir
$setup=Join-Path $dir 'GameJetty-v1.2.3-Setup.exe'
$copy=Join-Path $dir 'GameJetty-v1.2.3-Setup (1).exe'
$bad=Join-Path $dir 'GameJetty-v1.2.3-Setup (2).exe'
$tool=Join-Path $dir 'GameJetty-v1.2.3-Setup-Check.exe'
try {
    [IO.File]::WriteAllText($setup,'test fixture, not an application')
    Copy-Item -LiteralPath $setup -Destination $copy
    [IO.File]::WriteAllText($bad,'tampered')
    & "$PSScriptRoot/build.ps1" -Setup $setup -OutputFile $tool -Version 1.2.3
    $type=[Reflection.Assembly]::Load([IO.File]::ReadAllBytes($tool)).GetType('SetupAssistant',$true)
    $find=$type.GetMethod('Candidate',[Reflection.BindingFlags]'Static,NonPublic')
    if ($find.Invoke($null,@($dir+'\')) -cne $setup) {throw 'wrong adjacent file'}
    $deny=[Func[string,bool]]{param($name) $false}
    $approve=[Func[string,bool]]{param($name) $true}
    $invalid=[Func[string,bool]]{throw 'invalid file reached confirmation'}
    $unexpected=[Func[Diagnostics.ProcessStartInfo,int]]{throw 'unexpected process request'}
    $verify=[Func[Diagnostics.ProcessStartInfo,int]]{
        param($info)
        if (!$info.UseShellExecute -or $info.WorkingDirectory -cne $dir -or $info.Arguments -or
            $info.Verb -or $info.FileName -notin $setup,$copy) {throw 'invalid shell request'}
        try {
            [IO.File]::OpenWrite($info.FileName).Dispose()
            throw 'unlocked during launch'
        } catch [IO.IOException] {}
        77
    }
    foreach ($path in $setup,$copy) {
        if ($type::Check($path,$approve,$verify) -ne 77) {throw 'verified request expected'}
        if ($type::Check($path,$deny,$unexpected) -ne 0) {throw 'cancel expected'}
    }
    foreach ($path in $bad,$tool,'\\invalid\folder\GameJetty-v1.2.3-Setup.exe','GameJetty-v1.2.3-Setup.exe') {
        if ($type::Check($path,$invalid,$unexpected) -ne 2) {throw 'validation failure expected'}
    }
    Remove-Item -LiteralPath $setup
    if ($null -ne $find.Invoke($null,@([string]$dir))) {throw 'only exact names should be auto-detected'}
    & "$PSScriptRoot/../../scripts/check-binary.ps1" -File $tool
    'Setup assistant passed hash, duplicate, bad file, local path, confirmation and shell request checks.'
} finally {
    foreach ($path in $setup,$copy,$bad,$tool) {
        if (Test-Path -LiteralPath $path) {Remove-Item -LiteralPath $path}
    }
    Remove-Item -LiteralPath $dir
}
