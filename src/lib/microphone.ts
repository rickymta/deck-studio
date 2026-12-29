// The "Microphone" section's view of its plugin; see "Microphone" in protocol/PLUGINS.md.

import { invoke } from '@tauri-apps/api/core'
import type { DeviceView } from './pairing'

/** The official page of VB-CABLE. */
export const VB_CABLE_URL = 'https://vb-audio.com/Cable/'

export const MAX_GAIN = 400

export interface Output {
  id: string
  name: string
  /** A virtual cable: programs record what is played there, and nobody hears it. */
  virtual: boolean
  /** What programs now call the end they record; null if Windows does not show that end.
   *  Missing in older plugins. */
  recording?: string | null
}

export interface MicrophoneSettings {
  /** Id of the output; null for the virtual cable that is found. */
  output: string | null
  /** In percent, 0–400. */
  gain: number
  muted: boolean
  noiseSuppression: boolean
}

/** The phone that sends its microphone. */
export interface MicrophoneSource {
  deviceId: string
  name: string
}

export interface MicrophoneState {
  outputs: Output[]
  output: Output | null
  /** Why no sound arrives, if so. */
  error: string | null
  /** Why DeckStudio's own microphone is not among `outputs` although it should be. Missing in older plugins. */
  driverError?: string | null
  /** SoundStudio takes the phone; `output` gets it as well if it is not null. Missing in older plugins. */
  soundStudio?: boolean
  source: MicrophoneSource | null
  /** 0–100. */
  level: number
  settings: MicrophoneSettings
}

/** The phones to choose from: the connected ones, and the one that sends, in a steady order. */
export function phones(devices: DeviceView[], source: MicrophoneSource | null): MicrophoneSource[] {
  const list = devices
    .filter((d) => d.connected || d.deviceId === source?.deviceId)
    .map(({ deviceId, name }) => ({ deviceId, name }))
  if (source && !list.some((d) => d.deviceId === source.deviceId)) list.push(source)
  return list.sort((a, b) => a.name.localeCompare(b.name) || a.deviceId.localeCompare(b.deviceId))
}

/** Values of the output list: '' stands for the virtual cable that is found. */
export function outputOptions(state: MicrophoneState): { value: string; label: string }[] {
  const chosen = state.settings.output
  const options = [
    { value: '', label: 'Virtual cable (automatic)' },
    ...state.outputs.map((o) => ({ value: o.id, label: o.name })),
  ]
  if (chosen !== null && !state.outputs.some((o) => o.id === chosen)) {
    options.push({ value: chosen, label: 'Not connected' })
  }
  return options
}

/** What other programs call the end of the cable they record. */
export function recordingName(output: Output): string {
  if (output.recording) return output.recording
  // "CABLE Input (VB-Audio Virtual Cable)"; the one with 16 channels is "CABLE In 16ch (…)".
  const name = output.name.replace(/ *\(.*$/, '')
  return name.replace(/ in(put)?\b.*$/i, '') + ' Output'
}

/** The VB-CABLE that came with the app: mirrors `cable` in src-tauri/src/cable_cmd.rs. */
export type Cable = 'missing' | 'bundled' | 'restart' | 'installed'
export const cableState = () => invoke<Cable>('cable')
/** Runs the setup of VB-Audio; rejects with a sentence for the user. */
export const installCable = () => invoke<void>('install_cable')

/** Whether to say that a virtual cable is missing. SoundStudio gets the sound without one. */
export function needsCable(state: MicrophoneState): boolean {
  if (state.soundStudio) return false
  return state.settings.output === null && state.output === null && state.error === null
}
