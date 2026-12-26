# UI step 2: Phones, To-dos and Settings Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace seven sections (Planner, Devices, Phone audio, Webcam, Microphone, Plugins, General) with three: Phones, To-dos, Settings.

**Architecture:** A new pure module, `src/lib/phones.ts`, turns the device list, the plugins and the audio state into what the Phones page
shows. The components call the commands that exist today. Pages and Buttons stay as they are until step 3, so the sidebar has five sections.

**Tech Stack:** React 19, Tailwind 4, vitest, Tauri 2 commands (unchanged).

**Spec:** `docs/superpowers/specs/2026-12-26-deckstudio-desktop-ui-redesign-design.md`, sections 4 and 6–10.

## Global Constraints

- UI text in English. No new backend command, file format or protocol; no change to the Android app.
- Everything outside Pages and Buttons saves at once, except the to-do form and the OBS form.
- One phone at a time is the webcam and one the microphone; any number can be speakers.
- Waiting times stay: speaker 8 s, webcam and microphone 20 s.
- Branch `feature/ui-step-2`, from the finished step 1.
- Checks for every task: `pnpm test`, `pnpm lint`, `pnpm build`, `npx prettier --check src docs`.

## Review Focus

- A phone drops off the Wi-Fi while it is the webcam: its card stays with its switches, and does not jump to the one-line form
  while the plugin still names it as the source.
- The webcam moves to a second phone: the first switch goes off, and does not show "did not start".
- The Add phone dialog is closed before `start_pairing` answers: no pairing secret stays valid; reopening it at once still gets a working QR.
- A plugin fails or is removed while its settings block is open: the block goes, the page does not crash on a `null` state.
- Unsaved edits in Pages or Buttons survive a trip to Settings and back.

### Task 1: What the Phones page shows (`phones.ts`)

**Files:** create `src/lib/phones.ts`, `src/lib/phones.test.ts`.

**Produces:**

```ts
export type FeatureId = 'speaker' | 'webcam' | 'microphone'
export type FeatureStatus =
  | { kind: 'ready' | 'loading' | 'notInstalled' | 'installing' | 'starting' | 'off' | 'needsCable' }
  | { kind: 'failed' | 'unsupported'; reason: string }
export interface PhoneCard {
  deviceId: string
  name: string
  connected: boolean
  lastSeen: number | null
  speaker: { listenerId: number; volume: number } | null
  webcam: boolean
  microphone: boolean
}
export function featureStatus(id: FeatureId, plugins: Plugin[] | null, audio: PhoneAudio | null): FeatureStatus
export function phoneCards(
  devices: DeviceView[],
  audio: PhoneAudio | null,
  webcam: WebcamState | null,
  microphone: MicrophoneState | null,
): PhoneCard[]
export type SwitchState = 'off' | 'starting' | 'on' | 'failed'
export function switchState(on: boolean, startedAt: number | null, now: number, limitMs: number): SwitchState
```

- [ ] Tests for `featureStatus`: webcam not installed, installing, starting, failed (with the plugin's error), turned off, not supported on this
      computer; `ready` only with a non-null `state`, `starting` while it is null; microphone without a cable is `needsCable`
      (use `needsCable` of `microphone.ts`), but `ready` while `soundStudio` is true; speaker is `off` with the phone-audio plugin
      off and `unsupported` when `audio.supported` is false; `plugins` null is `loading`.
- [ ] Tests for `phoneCards`: connected first, then by `pairedAt`; a phone that is a source but not connected keeps `webcam: true`; a source
      missing from the device list still gets a card; browser listeners give no card.
- [ ] Tests for `switchState`: `on` wins over everything; `starting` until `limitMs`, then `failed`; `startedAt` null is `off`.
- [ ] Run (fails), implement, run (passes). Commit `feat(ui): work out what each phone can do`.

### Task 2: Phone cards

**Files:** create `src/components/phones/{PhoneCard,FeatureRow,FeatureNotice}.tsx`.

**Interfaces:**

- Consumes: Task 1.
- Produces: `PhoneCard({ card, status, audio, webcam, microphone, now, run })`, where `status` is `Record<FeatureId, FeatureStatus>` and `run` runs a
  command and shows its failure at the top of the page; `FeatureNotice({ id, status, plugin, run })`.

- [ ] A connected phone, or one that is a source, has a row for each feature that is `ready`; any other phone is one line with "Last seen".
- [ ] `FeatureRow` has a `Toggle` and uses `switchState`. It keeps the texts of `PhoneRow` and `IdlePhoneRow` for waiting and failing, with
      `Devices → Get the phone app` changed to `Add phone → Get the phone app`. If another phone takes over, a pending start ends as `off`.
- [ ] Commands: speaker `play_on_phone {deviceId}` / `disconnect_listener {id}` / `set_speaker_volume`; webcam and microphone `plugin_call` `start` /
      `stop`; `show_webcam_preview`.
- [ ] While on: speaker has the volume slider; webcam has `receivedText`, whether a program uses it, **Show preview** and the camera to
      choose; microphone has the level, **Mute** and the microphone to choose (or the SoundStudio text when `soundStudio`).
- [ ] **⋯** has **Unpair**, with the two-step confirmation of `DeviceList` (`requestRevoke` / `confirmRevoke`).
- [ ] `FeatureNotice`: one line above the cards for each feature that is not `ready`, as in the table of spec section 6: Install, Try again, Turn on,
      the reason, or the VB-CABLE help and its button. Nothing for `loading`.
- [ ] Move the volume slider and the level meter out of `PhoneAudioSection` and `MicrophoneSection` instead of copying them.
- [ ] Commit `feat(ui): one card for each phone`.

### Task 3: Add phone dialog

**Files:** create `src/components/phones/AddPhoneDialog.tsx`; change `src/components/{PairingPanel,PhoneAppCard}.tsx` to content without a `Card`.

**Produces:** `AddPhoneDialog({ open, onClose, devices, addresses, firstStep }: { firstStep: 'app' | 'pair'; addresses: string[]; … })`

- [ ] Two steps, `Get the phone app` and `Pair a phone`, each with a link to the other. The pairing step starts pairing when it is shown, and has the QR,
      the time left, **New QR** when it has expired, and the addresses to type below.
- [ ] After pairing: `Paired: <name>` and **Done**.
- [ ] Closing the dialog or going to the other step cancels pairing. If `start_pairing` answers after that, cancel then too, unless a newer start is
      under way.
- [ ] The panel no longer listens to `tray-add-device`; `App` does (Task 5).
- [ ] In the demo: open, close at once, open again: the QR is there. Commit `feat(ui): add a phone in a dialog`.

### Task 4: The Phones page

**Files:** create `src/components/sections/PhonesSection.tsx`, `src/components/phones/{WebcamSettings,MicrophoneSettings,PlaySource,BrowserListening}.tsx`,
`src/lib/usePhoneAudio.ts`.

**Interfaces:**

- Produces: `PhonesSection({ active, plugins, devices, info, failure, now, adding, onAdding, onChanged })`; `usePhoneAudio(active: boolean): { audio:
  PhoneAudio | null; failure: string | null; refresh: () => Promise<void> }`, the polling of `PhoneAudioSection` (1.5 s, only while `active`).

- [ ] Order: failures, notices, cards, then four blocks on `<details>`, closed at first: **Webcam settings**, **Microphone settings**, **What phones
      play**, **Listen without the app**. A block shows only while its feature is `ready` (also `needsCable` for Microphone settings, to choose an output).
- [ ] The blocks hold what the old sections hold: facing, resolution, frame rate, mirror, automatic preview; volume, noise, output with its
      warning; browser tab buttons and **Stop sending**; the switch, QR, links, **New link** and the browsers that listen, each with **Stop**.
- [ ] Mute is only in the phone's row, and the camera texts only once.
- [ ] No paired phone: a short text and **Add phone**.
- [ ] Commit `feat(ui): phones page`.

### Task 5: Settings, To-dos and the new sidebar

**Files:** create `src/components/sections/{SettingsSection,TodosSection}.tsx`, `src/components/settings/{FeatureList,ObsForm}.tsx`; modify `src/App.tsx`,
`src/lib/{dirty,plugins}.ts`, `src/lib/plugins.test.ts`, `src/components/shell/{Sidebar,TopBar,AppShell}.tsx`, `src/components/{TodoEditor,OffNote}.tsx`,
`src/components/buttons/{ButtonsPanel,Inspector,ActionForm}.tsx`, `src/components/pages/{PagesSection,WidgetInspector,options}.tsx`; delete the old
sections, `ObsSettings.tsx`, `AudioStatus.tsx`, `DeviceList.tsx`.

**Interfaces:**

- Produces: `SectionId = 'pages' | 'buttons' | 'phones' | 'todos' | 'settings'`; `type SettingsTarget = 'obs' | 'weather'`; a prop `onOpenSettings: (target:
  SettingsTarget) => void` on `PagesSection` and `ButtonsPanel`, handed down to `OptionsForm` and `ActionForm`.

- [ ] Test first, `visibleSections`: `['Pages', 'Buttons', 'Phones', 'To-dos', 'Settings']` with `null` plugins; no `To-dos` with the planner off, whatever the
      weather is; the webcam and the microphone change nothing.
- [ ] Settings cards: General, Features, Notifications (battery), About (version, port, folder).
- [ ] `FeatureList`: every plugin in one list, downloads first, with what `PluginRow` does today. OBS and Weather open to `ObsForm` and
      `PlacePicker`; opening through `SettingsTarget` opens the row and scrolls to it.
- [ ] `ObsForm`: **Save and connect** checks host and port, then calls `saveObsSettings`, then `setObsPassword` only when something was typed, then
      `testObs`, and shows its result. With "Connect to OBS" off it only saves and says `Saved`. An empty password field keeps the stored one; **Clear password** stays
      apart. The warnings about a broken `obs.json` and the missing keychain stay. A result of an older test never replaces a newer one.
- [ ] The Weather widget options show the city and **Change**; the OBS action shows `statusLabel` and **OBS settings** unless connected.
- [ ] The card with OBS and the computer's audio leaves the Buttons page.
- [ ] `TodoEditor`: note, date and time show once the title has text or one of them has a value. Edit, Delete and the arrows show on hover or `focus-within`,
      and always while a deletion waits for its confirmation. They stay in the tab order.
- [ ] `App`: `tray-add-device` opens Phones with the dialog at `pair`. The app starts at Phones when the first `list_devices` answers with an empty
      list, unless the user has already chosen a section. The phone count in the top bar is a button to Phones; the version leaves the top bar.
- [ ] Sidebar icons, drawn like those in `src/components/pages/PageIcon.tsx`.
- [ ] `grep -rn "under Plugins\|Devices →\|Phone audio\b" src` finds no text that sends the user to a section that is gone. Plugin names stay.
- [ ] Commit `feat(ui): settings, to-dos and a shorter sidebar`.

### Task 6: Sample data, guide, trial

**Files:** modify `src/lib/demo.ts`, `src/lib/demo.test.ts`, `docs/guide.md`, `README.md`, `docs/images/{phone-audio,webcam}.png` and others that show an old section.

- [ ] Sample data: `?webcam=failed`, `?webcam=off` and `?cable=none` in the address of the demo show those states; by default one phone is connected and
      one is not.
- [ ] Guide and README name the new sections: grep them for `Planner`, `Devices`, `Phone audio`, `Plugins`, `General` as section names. New pictures from the demo.
- [ ] Look at every page at 900×600, 1280×800 and 2048×1152, and use the keyboard alone to start a webcam and to edit a to-do.
- [ ] Go through the rows of spec section 9 that concern this step: each thing still has its place.
- [ ] Run every check, and `cargo test -p deckstudio-desktop`. Commit `docs: the new sections`.
- [ ] Trial build. On the real phone: speaker, webcam with preview, microphone, pairing from the tray, unpairing and pairing again. Wait for the user's word
      before the plan of step 3.
