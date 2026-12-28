import { describe, expect, it } from 'vitest'
import {
  needsCable,
  outputOptions,
  phones,
  recordingName,
  type MicrophoneState,
  type Output,
} from './microphone'
import type { DeviceView } from './pairing'

const cable: Output = {
  id: 'cable',
  name: 'CABLE Input (VB-Audio Virtual Cable)',
  virtual: true,
}
const speakers: Output = { id: 'speakers', name: 'Speakers (Realtek)', virtual: false }

const state: MicrophoneState = {
  outputs: [speakers, cable],
  output: cable,
  error: null,
  source: null,
  level: 0,
  settings: { output: null, gain: 100, muted: false, noiseSuppression: true },
}
const withOutput = (output: string | null) => ({ ...state.settings, output })

const device = (deviceId: string, name: string, connected: boolean): DeviceView => ({
  deviceId,
  name,
  connected,
  pairedAt: 0,
  lastSeen: null,
})

describe('microphone', () => {
  it('lists the connected phones and the one that sends', () => {
    const devices = [
      device('1', 'Pixel', true),
      device('2', 'Galaxy', true),
      device('3', 'Old', false),
    ]
    expect(phones(devices, null).map((p) => p.name)).toEqual(['Galaxy', 'Pixel'])
    expect(phones(devices, { deviceId: '3', name: 'Old' })).toHaveLength(3)
    expect(phones([], { deviceId: '4', name: 'New' })).toEqual([{ deviceId: '4', name: 'New' }])
  })

  it('lists the outputs, and the chosen one even when it is gone', () => {
    expect(outputOptions(state).map((o) => o.value)).toEqual(['', 'speakers', 'cable'])
    expect(outputOptions({ ...state, settings: withOutput('cable') })).toHaveLength(3)
    expect(outputOptions({ ...state, settings: withOutput('gone') }).at(-1)).toEqual({
      value: 'gone',
      label: 'Not connected',
    })
  })

  it('names the other end of the cable', () => {
    const named = (name: string) => recordingName({ ...cable, name })
    expect(recordingName(cable)).toBe('CABLE Output')
    expect(named('CABLE In 16ch (VB-Audio Virtual Cable)')).toBe('CABLE Output')
    expect(named('CABLE-A Input (VB-Audio Cable A)')).toBe('CABLE-A Output')
    const renamed = {
      ...cable,
      name: 'SoundStudio',
      recording: 'CABLE Output (VB-Audio Virtual Cable)',
    }
    expect(recordingName(renamed)).toBe('CABLE Output')
    expect(recordingName({ ...renamed, recording: 'DeckStudio Microphone' })).toBe(
      'DeckStudio Microphone',
    )
  })

  it('says when a cable is missing', () => {
    expect(needsCable(state)).toBe(false)
    const none = { ...state, outputs: [speakers], output: null }
    expect(needsCable(none)).toBe(true)
    expect(needsCable({ ...none, error: 'Windows does not list its sound devices' })).toBe(false)
    expect(needsCable({ ...none, settings: withOutput('gone') })).toBe(false)
    expect(needsCable({ ...none, soundStudio: true })).toBe(false)
  })
})
