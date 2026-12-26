# UI step 1: small fixes Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Remove the small annoyances of the desktop app without moving anything between sections.

**Architecture:** Only React components, their texts and the guide change. No command, file format or protocol does.

**Tech Stack:** React 19, Tailwind 4, vitest.

**Spec:** `docs/superpowers/specs/2026-12-26-deckstudio-desktop-ui-redesign-design.md`, sections 10 and 11 (step 1).

## Global Constraints

- UI text in English.
- No change to `panel.json`, `deck.json`, the phone or plugin protocols, or the Android app.
- Branch `feature/ui-step-1`, from a commit that has both `feature/webcam-preview` and `feature/soundstudio-link`.
- Checks for every task: `pnpm test`, `pnpm lint`, `pnpm build`, `npx prettier --check src docs`.

## Review Focus

- Clear on a page with unsaved edits: the dialog names the page that is open, and Cancel changes nothing.
- The second state of a button ("when it is on") uses the same picker: its texts and aria labels must stay distinct from the first.
- Texts that name a section ("Devices → Get the phone app") still name one that exists.

### Task 1: Ask before Clear

**Files:** modify `src/components/pages/PagesSection.tsx`.

- [ ] Add `'clear'` to `OpenDialog`; `onClear` only opens it. In `confirm`: title `Clear page?`, text `All widgets on “<page name>” will be
      removed.`, action `Clear page`. Its `run` does what `onClear` does today, then closes the dialog.
- [ ] In the demo (`pnpm dev`): Clear → Cancel leaves the page as it was and Save stays disabled; Clear → Clear page empties
      it; Revert brings it back.
- [ ] Commit `feat(ui): ask before clearing a page`.

### Task 2: Order and repeated texts

**Files:** modify `src/components/sections/{DevicesSection,WebcamSection,MicrophoneSection}.tsx`,
`src/components/buttons/ButtonsPanel.tsx`.

- [ ] `DevicesSection` order: `Alert`, `DeviceList`, `PairingPanel`, `PhoneAppCard`, manual address, battery warnings. With no paired
      device: `PhoneAppCard`, `PairingPanel`, manual address, battery warnings, and no empty list.
- [ ] `WebcamSection`, card Phones: the description is only `In your video program, choose the camera “DeckStudio Webcam”.`
- [ ] `MicrophoneSection`, card Phones: no description.
- [ ] `ButtonsPanel`: the card with OBS and the audio status moves below `PresetLibrary`. When OBS is off it still shows the audio status.
- [ ] Look at the four sections in the demo at 1280×800, with and without paired devices.
- [ ] Commit `feat(ui): put what is used most first`.

### Task 3: Plain words

**Files:** modify `src/components/buttons/{FacePicker,StateEditor,Inspector}.tsx`, `src/components/sections/MicrophoneSection.tsx`,
`src/components/DeviceList.tsx`, `src/components/pages/PageHeader.tsx`, `docs/guide.md`.

- [ ] Replace:

| Where | Now | New |
|---|---|---|
| FacePicker legend; kinds | `Face`; `Glyph`, `Built-in` | `Icon`; `Text`, `Icons` |
| StateEditor legend | `State` | `When it is on` |
| StateEditor | `On face`, `Different face when on` | `Icon when on`, `Different icon when on` |
| Inspector legend and radiogroup | `Mode` | `Press` |
| MicrophoneSection | `Play into` | `Send the sound to` |
| DeviceList | `Revoke`, `Revoke <name>? …`, aria `Confirm revoke` | `Unpair`, `Unpair <name>? …`, `Confirm unpair` |
| PageHeader toggle | `Shown` | `Show on phone` |

- [ ] `FacePicker` compares its legend with `'Face'` to choose the aria prefix: compare with the new default legend.
- [ ] Only shown texts and aria labels change: names in code, `deck.json` and the protocol stay.
- [ ] `grep -rn "Glyph\|Built-in\|Play into\|Revoke\|On face" src docs/guide.md`: what is left is code or data, not text for the user.
- [ ] "Downloads" and "Parts of DeckStudio" stay until step 2 replaces that page.
- [ ] Commit `feat(ui): plainer words`.

### Task 4: Finish

- [ ] Run every check above, and `cargo test -p deckstudio-desktop`.
- [ ] Build a trial with the steps used for the webcam preview (`trial/`) and give it to the user. Wait for their word before step 2.
