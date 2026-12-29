# DeckStudio Microphone, the driver

Shows a microphone in Windows 11 (x64) that carries what a program writes into it: the sound of the phone.
Not signed by Microsoft yet, so it runs in test machines only and is not part of a release.
**Do not install it on a computer you use.**

- `src/driver.cpp`: the driver, on PortCls and WaveRT; parts are from Microsoft's Simple Audio Sample (`LICENSE`)
- `src/ring.h`: the waiting sound, without anything of the kernel, so that `tests/ring_test.cpp` tests it
- `src/interface.h`: how sound gets in; `plugins/microphone/src/win_driver.rs` is the other side
- `tests/probe.cpp`: records, writes, measures and misbehaves in the test machine; `probe self` checks its own judgement anywhere

## Build

Needs the C++ tools of Visual Studio. The driver kit comes from NuGet and is not installed.

```powershell
drivers\microphone\get-wdk.ps1            # once
drivers\microphone\build.ps1              # out\package, not signed
drivers\microphone\build.ps1 -Test        # the ring buffer
drivers\microphone\build.ps1 -Analyze     # static analysis for drivers
drivers\microphone\build.ps1 -Probe       # out\probe.exe
```

## Test machine

Needs VMware Workstation and an ISO of Windows 11. The machine is new, has no network and trusts a certificate
that is made for it.

```powershell
drivers\microphone\vm\new-vm.ps1 -WindowsIso <iso> -Folder D:\DeckStudio-VM
drivers\microphone\vm\in-vm.ps1 -Restore clean -Run 'Get-PnpDevice -Class Media'
```

`tests/endurance.ps1`, `tests/browser.ps1` and `tests/sleep.ps1` run there; `RESULTS.md` has what came out.

The plugin installs the driver when the three files of `out\package` lie beside `deckstudio-microphone.exe`.
Sign the driver for the machine with `build.ps1 -Pfx D:\DeckStudio-VM\test.pfx -PfxPassword (gc D:\DeckStudio-VM\password.txt)`.
