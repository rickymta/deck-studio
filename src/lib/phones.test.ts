import { describe, expect, it } from 'vitest'
import type { MicrophoneState } from './microphone'
import type { DeviceView } from './pairing'
import type { PhoneAudio } from './phoneAudio'
import { featureStatus, isBusy, phoneCards, takenOver } from './phones'
import type { Plugin } from './plugins'
import type { WebcamState } from './webcam'

const plugin = (id: string, patch: Partial<Plugin> = {}): Plugin => ({
  ...{ id, name: id, description: '', builtIn: false, supported: true, installed: true },
  ...{ enabled: true, status: 'running', error: null, state: {} },
  ...patch,
})
const audio: PhoneAudio = {
  ...{ supported: true, error: null, idlePhones: [], browser: null, tabShared: false },
  listeners: [
    { kind: 'phone', id: 7, deviceId: 'a', name: 'A', volume: 60 },
    { kind: 'browser', id: 8, ip: '10.0.0.2' },
  ],
}
const microphone: MicrophoneState = {
  ...{ outputs: [], output: null, error: null, source: null, level: 0 },
  settings: { output: null, gain: 100, muted: false, noiseSuppression: true },
}

describe('featureStatus', () => {
  const webcam = (patch: Partial<Plugin>) =>
    featureStatus('webcam', [plugin('webcam', patch)], null)

  it('is loading until the plugins are known', () => {
    expect(featureStatus('webcam', null, null)).toEqual({ kind: 'loading' })
    expect(featureStatus('speaker', null, audio)).toEqual({ kind: 'loading' })
  })

  it('follows the webcam plugin', () => {
    const none = { installed: false, enabled: false, status: 'off', state: null } as const
    expect(webcam(none)).toEqual({ kind: 'notInstalled' })
    expect(webcam({ ...none, supported: false }).kind).toBe('unsupported')
    expect(featureStatus('webcam', [], null).kind).toBe('unsupported')
    expect(webcam({ ...none, status: 'installing' })).toEqual({ kind: 'installing' })
    expect(webcam({ status: 'starting' })).toEqual({ kind: 'starting' })
    expect(webcam({ state: null })).toEqual({ kind: 'starting' })
    expect(webcam({ status: 'failed', error: 'No camera' })).toEqual({
      kind: 'failed',
      reason: 'No camera',
    })
    expect(webcam({ enabled: false, status: 'off', state: null })).toEqual({ kind: 'off' })
    expect(webcam({})).toEqual({ kind: 'ready' })
  })

  it('says when the microphone has no cable, unless SoundStudio plays it', () => {
    const status = (state: MicrophoneState) =>
      featureStatus('microphone', [plugin('microphone', { state })], null).kind
    expect(status(microphone)).toBe('needsCable')
    expect(status({ ...microphone, soundStudio: true })).toBe('ready')
    expect(
      status({ ...microphone, output: { id: 'c', name: 'CABLE', virtual: true, recording: null } }),
    ).toBe('ready')
  })

  it('follows the speaker', () => {
    const part = (enabled: boolean) => [plugin('phone-audio', { builtIn: true, enabled })]
    expect(featureStatus('speaker', part(false), audio)).toEqual({ kind: 'off' })
    expect(featureStatus('speaker', part(true), null)).toEqual({ kind: 'loading' })
    expect(featureStatus('speaker', part(true), audio)).toEqual({ kind: 'ready' })
    expect(featureStatus('speaker', part(true), { ...audio, supported: false }).kind).toBe(
      'unsupported',
    )
  })
})

describe('phoneCards', () => {
  const device = (deviceId: string, pairedAt: number, connected: boolean): DeviceView => ({
    ...{ deviceId, name: deviceId.toUpperCase(), pairedAt, connected, lastSeen: null },
  })
  const source = (deviceId: string) =>
    ({ source: { deviceId, name: deviceId.toUpperCase() } }) as WebcamState

  it('puts connected phones first, then the earliest paired', () => {
    const list = [device('c', 3, false), device('b', 2, true), device('a', 1, true)]
    expect(phoneCards(list, null, null, null).map((c) => c.deviceId)).toEqual(['a', 'b', 'c'])
  })

  it('knows what each phone does; browsers have no card', () => {
    const list = [device('a', 1, true), device('b', 2, true)]
    const cards = phoneCards(list, audio, source('b'), null)
    expect(cards).toHaveLength(2)
    expect(cards[0]).toMatchObject({ speaker: { listenerId: 7, volume: 60 }, webcam: false })
    expect(cards[1]).toMatchObject({ speaker: null, webcam: true, microphone: false })
  })

  it('keeps the card of a phone that dropped off while it is the webcam', () => {
    const [card] = phoneCards([device('b', 2, false)], null, source('b'), null)
    expect(card).toMatchObject({ connected: false, webcam: true })
    expect(isBusy(card)).toBe(true)
    expect(isBusy(phoneCards([device('b', 2, false)], null, null, null)[0])).toBe(false)
  })

  it('shows a source that is not in the list, once', () => {
    const mic = { ...microphone, source: { deviceId: 'x', name: 'X' } }
    const cards = phoneCards([], null, source('x'), mic)
    expect(cards).toHaveLength(1)
    expect(cards[0]).toMatchObject({ name: 'X', paired: false, webcam: true, microphone: true })
  })
})

describe('takenOver', () => {
  it('is true only when a third phone became the source', () => {
    expect(takenOver(null, null, 'me')).toBe(false)
    expect(takenOver('old', 'old', 'me')).toBe(false)
    expect(takenOver('old', 'me', 'me')).toBe(false)
    expect(takenOver('old', 'new', 'me')).toBe(true)
  })
})
