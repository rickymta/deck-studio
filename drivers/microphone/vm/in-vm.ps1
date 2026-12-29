<#
Copies files into the test machine and runs a script there as administrator. Prints its output and
ends with its exit code. The machine is started if it is off.
#>
param(
    [Parameter(Mandatory)][string]$Run,
    [string[]]$Files = @(),
    # Goes back to this snapshot first.
    [string]$Restore,
    [string]$Folder = 'D:\DeckStudio-VM',
    [string]$Machine = 'dsmic-test'
)
$ErrorActionPreference = 'Stop'
$vmrun = "${env:ProgramFiles(x86)}\VMware\VMware Workstation\vmrun.exe"
$vmx = "$Folder\$Machine\$Machine.vmx"
$guest = @('-T', 'ws', '-gu', 'Administrator', '-gp', (Get-Content "$Folder\password.txt" -Raw).Trim())

function Test-On { (& $vmrun list) -contains $vmx }
function Invoke-Vm([string[]]$Arguments) {
    $said = & $vmrun @Arguments
    if ($LASTEXITCODE -ne 0) { throw "vmrun $($Arguments | Where-Object { $_ -match '^[a-z]+[A-Z]' } | Select-Object -First 1): $said" }
}

if ($Restore) {
    if (Test-On) { Invoke-Vm '-T', 'ws', 'stop', $vmx, 'hard' }
    Invoke-Vm '-T', 'ws', 'revertToSnapshot', $vmx, $Restore
}
if (-not (Test-On)) { Invoke-Vm '-T', 'ws', 'start', $vmx, 'nogui' }
# Until someone is logged on, there is no sound.
$until = (Get-Date).AddMinutes(4)
while ($true) {
    & $vmrun @guest runProgramInGuest $vmx -interactive 'C:\Windows\System32\cmd.exe' '/c exit 0' | Out-Null
    if ($LASTEXITCODE -eq 0) { break }
    if ((Get-Date) -gt $until) { throw 'The machine does not answer.' }
    Start-Sleep 2
}
& $vmrun @guest createDirectoryInGuest $vmx C:\test | Out-Null
foreach ($file in $Files) {
    Invoke-Vm ($guest + 'copyFileFromHostToGuest', $vmx, (Resolve-Path $file).Path, "C:\test\$(Split-Path -Leaf $file)")
}
$script = [IO.Path]::GetTempFileName()
$log = [IO.Path]::GetTempFileName()
try {
    # The transcript of the script is a file: vmrun does not pass on what a program says.
    Set-Content $script -Encoding utf8 -Value @"
`$ErrorActionPreference = 'Continue'; `$code = 0; Set-Location C:\test
& { try { & {
$Run
}; if (`$LASTEXITCODE) { `$script:code = `$LASTEXITCODE } } catch { "`$_"; `$script:code = 1 } } *>&1 | Out-String -Stream -Width 200 | Out-File C:\test\log.txt -Encoding utf8
exit `$code
"@
    Invoke-Vm ($guest + 'copyFileFromHostToGuest', $vmx, $script, 'C:\test\run.ps1')
    & $vmrun @guest runProgramInGuest $vmx -activeWindow -interactive 'C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe' -NoProfile -ExecutionPolicy Bypass -File C:\test\run.ps1 | Out-Host
    $code = $LASTEXITCODE
    Invoke-Vm ($guest + 'copyFileFromGuestToHost', $vmx, 'C:\test\log.txt', $log)
    Get-Content $log -Encoding utf8
} finally {
    Remove-Item $script, $log
}
exit $code
