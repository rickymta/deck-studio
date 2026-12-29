# Runs once in the new test machine, from the CD that new-vm.ps1 makes.
Start-Transcript C:\first-logon.txt
powercfg /change standby-timeout-ac 0
powercfg /change monitor-timeout-ac 0
foreach ($service in 'wuauserv', 'UsoSvc', 'WSearch', 'SysMain') { Set-Service $service -StartupType Disabled }
# A crash must leave a dump and restart, so that the tests notice it.
$crash = 'HKLM:\SYSTEM\CurrentControlSet\Control\CrashControl'
Set-ItemProperty $crash CrashDumpEnabled 3
Set-ItemProperty $crash AutoReboot 1
# Programs may use microphones.
$privacy = 'SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone'
foreach ($key in "HKLM:\$privacy", "HKCU:\$privacy", "HKCU:\$privacy\NonPackaged") {
    New-Item $key -Force | Out-Null
    Set-ItemProperty $key Value Allow
}
bcdedit /set testsigning on
# Import-Certificate may not write to TrustedPublisher.
foreach ($store in 'Root', 'TrustedPublisher') { certutil -f -addstore $store "$PSScriptRoot\test.cer" }
$tools = 'D', 'E', 'F', 'G' | Where-Object { Test-Path "${_}:\setup64.exe" } | Select-Object -First 1
Start-Process "${tools}:\setup64.exe" -ArgumentList '/S', '/v"/qn REBOOT=R"' -Wait
Set-Content C:\ready.txt 'ready'
Stop-Transcript
shutdown /s /t 5
