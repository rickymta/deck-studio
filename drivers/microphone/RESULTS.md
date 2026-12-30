# What was measured

2026-12-29, in two copies of the test machine (`vm/new-vm.ps1`: Windows 11 22H2, 4 processors, 4 GB, VMware Workstation 16) on a
computer with other work to do. Driver Verifier was on with its standard checks where it says so. Never on a real computer, and
never with a signature of Microsoft.

| What                                                                                | Result                                                                                                |
| ----------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------- |
| Name                                                                                | "DeckStudio Microphone (DeckStudio)" in Windows and Edge                                              |
| Nobody writes                                                                       | only zeros                                                                                            |
| Tone of 1 kHz for 60 s, verifier on                                                 | right loudness; 2 breaks, when the writer was late by up to 51 ms while the driver holds 25 ms        |
| The same, exclusive, for 20 s                                                       | no lost or repeated sample                                                                            |
| Delay from the writer to a program, 25 ms waiting in the driver                     | 20.2 ms in the middle, 11.4 to 32.7 ms                                                                |
| Two programs record, one stops                                                      | the other has no gap                                                                                  |
| The writer is killed                                                                | one cut, then silence                                                                                 |
| 10,000 private calls of wrong sizes                                                 | refused, the driver works on                                                                          |
| Buffers of up to 4 GB asked for                                                     | never more than 192 KB given                                                                          |
| Sleep (S1) and wake while recording                                                 | the sound comes back without opening again; some cuts while VMware still loads the memory             |
| Edge with `getUserMedia`, the real plugin and a listener on the pipe of SoundStudio | both hear the tone; in one of 8 runs, right after the machine had slept, Edge heard it 8 dB too quiet |
| Edge with `getUserMedia` and the tone of the probe, verifier on                     | 3 of 3 runs hear it, at about -25.6 dB                                                                |
| 200 times opened and closed, verifier on                                            | no crash, 21 s                                                                                        |
| 200 times installed and removed, verifier on                                        | no crash, 891 s; the driver was loaded 200 times and unloaded 200 times                               |
| One hour of recording, verifier on                                                  | **not whole**: 4,610 breaks, 98.8 % of the samples, no crash; see below                               |
| Installing and removing without administrator rights at first                       | works; the default microphone stays what it was                                                       |
| Another version of the driver                                                       | Windows gives the microphone a new id; it stays the default if it was                                 |
| The same driver again                                                               | nothing changes                                                                                       |
| Removed while a program records                                                     | the program gets silence, no crash; the rest is done at the next restart                              |

The numbers are of the final driver (c434364). Sleep and the 8 runs with the real plugin and SoundStudio were measured with an earlier
one and not repeated.

## The hour of recording

An earlier driver failed it: 2,227 breaks, 99.6 % of the samples, no crash. It only moved on when Windows asked, so the writer saw
enough sound waiting although time had passed. c434364 fixed that.

The final driver did not pass it either: 4,610 breaks, 98.8 % of the samples, 3,011 gaps reported by Windows, no crash. The writer was
late 2,801 times, at worst by 1,625 ms, while the driver holds 25 ms. 3,815 of the breaks came in the last 23 minutes, after a second
machine had started on the same computer; a forgotten search took most of a processor core there for the last half hour, too.
Six minutes in a row before that had none.

The hour did not record what each break came from. `probe check` does so now: it compares every break with the times at which the sound
had to run out, because the next write came more than 25 ms after the driver was last asked. On the busy computer, with the final
driver, all 161 breaks of 45 s lay in those times, which were 4.6 s together, and all 23 breaks of another 40 s. None was left that only
the driver could explain. That makes the late writer the likely cause of the hour's breaks, but does not prove it for each.

In 10 s of exclusive recording at the same time there were 8 breaks, in 4 pairs, and the writer was too late 4 times. The probe cannot match
the two there, so their cause is open.

Five minutes on a calmer computer (2026-12-30, final driver, verifier off): 100.0 % of the samples, 6 breaks at three moments, no crash.
The writer was too late at exactly three moments, at worst by 31 ms, and `probe check` puts all 6 breaks there: none lost by Windows,
none unexplained.

**No long recording without a break exists yet**, and the hour was not repeated. What is left comes from a writer that is late by more than the
25 ms the driver holds, which a machine without a virtual processor may not show; that is not tried.

## Known

- Programs that remember a microphone by its id lose it when another version of the driver is installed. The files of the driver
  should therefore only change when the driver does, not with every release.
- Windows silences every microphone while the computer is locked.

## Not tried

Refusing the question for administrator rights by hand, sleep states other than S1, a real computer, Telegram, Meet, Zoom, Riot Vanguard,
Microsoft's HLK tests.
