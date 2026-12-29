<#
Runs in the test machine, beside probe.exe: the computer sleeps for about 20 s while the microphone is recorded.
#>
$ErrorActionPreference = 'Stop'
# Lets timers wake the computer.
powercfg /setacvalueindex scheme_current sub_sleep rtcwake 1
# Windows silences every microphone while the computer is locked, so it must not ask for a password.
powercfg /setacvalueindex scheme_current sub_none consolelock 0
Set-ItemProperty 'HKCU:\Control Panel\Desktop' DelayLockInterval 0xFFFFFFFF -Type DWord
powercfg /setactive scheme_current
$record = Start-Process "$PSScriptRoot\probe.exe" 'sleep 120' -NoNewWindow -PassThru -RedirectStandardOutput "$PSScriptRoot\sleep.txt"
$null = $record.Handle
Add-Type -Namespace Win32 -Name Power -MemberDefinition @'
[DllImport("powrprof.dll", SetLastError = true)] public static extern bool SetSuspendState(bool hibernate, bool force, bool noWake);
[DllImport("kernel32.dll")] public static extern IntPtr CreateWaitableTimer(IntPtr security, bool manual, string name);
[DllImport("kernel32.dll", SetLastError = true)] public static extern bool SetWaitableTimer(IntPtr timer, ref long due, int period, IntPtr done, IntPtr argument, bool wake);
'@
Start-Sleep 4
$timer = [Win32.Power]::CreateWaitableTimer([IntPtr]::Zero, $true, $null)
$due = (Get-Date).AddSeconds(20).ToFileTimeUtc()
if (-not [Win32.Power]::SetWaitableTimer($timer, [ref]$due, 0, [IntPtr]::Zero, [IntPtr]::Zero, $true)) { throw 'no timer' }
"sleeps: $([Win32.Power]::SetSuspendState($false, $true, $false))"
$record.WaitForExit()
Get-Content "$PSScriptRoot\sleep.txt"
if ($record.ExitCode -ne 0) { throw 'The microphone did not survive.' }
