<#
Runs in the test machine, beside probe.exe, deckstudio-microphone.exe and the files of the driver. Ends with 1 if anything is wrong.

  endurance.ps1 -Verifier          checks the driver much more strictly from the next start on
  endurance.ps1 -Install 200       installs and removes the driver so many times
  endurance.ps1 -Cycle 200         opens and closes the recording so many times
  endurance.ps1 -Hold 3600         records a tone for so many seconds and looks for lost sound
#>
param([switch]$Verifier, [int]$Install, [int]$Cycle, [int]$Hold)
$ErrorActionPreference = 'Stop'
$plugin = "$PSScriptRoot\deckstudio-microphone.exe"
$probe = "$PSScriptRoot\probe.exe"

function Get-Ours { Get-PnpDevice -ErrorAction SilentlyContinue | Where-Object HardwareID -Contains 'ROOT\DeckStudioMicrophone' }
function Get-Packages { Get-ChildItem C:\Windows\INF\oem*.inf | Where-Object { Select-String -Quiet -SimpleMatch DeckStudioMicrophone $_ } }
function Invoke-Program([string]$Program, [string[]]$Arguments) {
    $ErrorActionPreference = 'Continue'
    & $Program @Arguments 2>&1 | ForEach-Object { "$_" }
    if ($LASTEXITCODE -ne 0) { throw "$(Split-Path -Leaf $Program) $Arguments ended with $LASTEXITCODE" }
}

$started = Get-Date
if ($Verifier) {
    & verifier.exe /standard /driver deckstudio-microphone.sys
    # 2 means: after a restart.
    if ($LASTEXITCODE -notin 0, 2) { throw "verifier ended with $LASTEXITCODE" }
    $global:LASTEXITCODE = 0
}
for ($i = 1; $i -le $Install; ++$i) {
    Invoke-Program $plugin '--install'
    $ours = @(Get-Ours)
    if ($ours.Count -ne 1 -or $ours[0].Status -ne 'OK') { throw "Time ${i}: $($ours.Count) devices, $($ours.Status)" }
    Invoke-Program $plugin '--uninstall'
    if (@(Get-Ours).Count) { throw "Time ${i}: the device is still there" }
    if (@(Get-Packages).Count) { throw "Time ${i}: the package is still there" }
}
if ($Install) { "$Install times installed and removed" }
if ($Cycle) { Invoke-Program $probe 'cycle', $Cycle }
if ($Hold) { Invoke-Program $probe 'check', $Hold, 1000 }
$crashes = @(Get-ChildItem C:\Windows\Minidump\*.dmp, C:\Windows\MEMORY.DMP -ErrorAction SilentlyContinue)
if ($crashes) { throw "Windows has crashed: $($crashes.Name)" }
"Without a crash, $([int]((Get-Date) - $started).TotalSeconds) s"
