# What was measured

2026-12-29, in two copies of the test machine (`vm/new-vm.ps1`: Windows 11 22H2, 4 processors, 4 GB, VMware Workstation 16) on a
computer with other work to do. Driver Verifier was on with its standard checks where it says so. Never on a real computer, and
never with a signature of Microsoft.

| What | Result |
|---|---|
| Name | "DeckStudio Microphone (DeckStudio)" in Windows and Edge |
| Nobody writes | only zeros |
| Tone of 1 kHz, shared and exclusive | right loudness, no lost or repeated sample |
| Delay from the writer to a program, 25 ms waiting in the driver | 17 to 19 ms in the middle, 29 ms at most |
| Two programs record, one stops | the other has no gap |
| The writer is killed | one cut, then silence |
| 10,000 private calls of wrong sizes | refused, the driver works on |
| Buffers of up to 4 GB asked for | never more than 192 KB given |
| Sleep (S1) and wake while recording | the sound comes back without opening again; some cuts while VMware still loads the memory |
| Edge with `getUserMedia`, the real plugin and a listener on the pipe of SoundStudio | both hear the tone; in one of 8 runs, right after the machine had slept, Edge heard it 8 dB too quiet |
| 200 times opened and closed, verifier on | no crash |
| 200 times installed and removed, verifier on | @INSTALL@ |
| One hour of recording, verifier on | @HOLD@ |
| Installing and removing without administrator rights at first | works; the default microphone stays what it was |
| Another version of the driver | Windows gives the microphone a new id; it stays the default if it was |
| The same driver again | nothing changes |
| Removed while a program records | the program gets silence, no crash; the rest is done at the next restart |

The hour ran with the driver before the limit of the buffer was added; everything else was repeated with it, or does not depend on it.

## Known

- Programs that remember a microphone by its id lose it when another version of the driver is installed. The files of the driver
  should therefore only change when the driver does, not with every release.
- Windows silences every microphone while the computer is locked.

## Not tried

Refusing the question for administrator rights by hand, sleep states other than S1, a real computer, Telegram, Meet, Zoom, Riot Vanguard,
Microsoft's HLK tests.
