// What the Phones page shows: which features work on this computer, and what each phone does now.

import { needsCable, type MicrophoneState } from './microphone'
import { sortDevices, type DeviceView } from './pairing'
import type { PhoneAudio } from './phoneAudio'
import type { Plugin } from './plugins'
import type { WebcamState } from './webcam'

export type FeatureId = 'speaker' | 'webcam' | 'microphone'
export const FEATURES: FeatureId[] = ['speaker', 'webcam', 'microphone']

export const FEATURE_NAME: Record<FeatureId, string> = {
  speaker: 'Speaker',
  webcam: 'Webcam',
  microphone: 'Microphone',
}
export const FEATURE_PLUGIN: Record<FeatureId, string> = {
  speaker: 'phone-audio',
  webcam: 'webcam',
  microphone: 'microphone',
}
/** A phone that has not started by then will not; it may have to ask its user first. */
export const START_MS: Record<FeatureId, number> = {
  speaker: 8_000,
  webcam: 20_000,
  microphone: 20_000,
}

export type FeatureStatus =
  | {
      kind: 'ready' | 'loading' | 'notInstalled' | 'installing' | 'starting' | 'off' | 'needsCable'
    }
  | { kind: 'failed' | 'unsupported'; reason: string }

const UNSUPPORTED: Record<FeatureId, string> = {
  speaker: 'The phone speaker works on Windows only.',
  webcam: 'The webcam needs Windows 11.',
  microphone: 'The microphone works on Windows only.',
}

/** Whether phones can do this now, or what is in the way. */
export function featureStatus(
  id: FeatureId,
  plugins: Plugin[] | null,
  audio: PhoneAudio | null,
): FeatureStatus {
  if (!plugins) return { kind: 'loading' }
  const unsupported: FeatureStatus = { kind: 'unsupported', reason: UNSUPPORTED[id] }
  const plugin = plugins.find((p) => p.id === FEATURE_PLUGIN[id])
  if (!plugin) return unsupported
  if (id === 'speaker') {
    if (!plugin.enabled) return { kind: 'off' }
    if (!audio) return { kind: 'loading' }
    return audio.supported ? { kind: 'ready' } : unsupported
  }
  if (plugin.status === 'installing') return { kind: 'installing' }
  if (!plugin.installed) return plugin.supported ? { kind: 'notInstalled' } : unsupported
  if (plugin.status === 'failed') {
    return { kind: 'failed', reason: plugin.error ?? 'It stopped working.' }
  }
  if (!plugin.enabled || plugin.status === 'off') return { kind: 'off' }
  if (plugin.status === 'starting' || !plugin.state) return { kind: 'starting' }
  if (id === 'microphone' && needsCable(plugin.state as MicrophoneState)) {
    return { kind: 'needsCable' }
  }
  return { kind: 'ready' }
}

/** The state of a downloaded plugin while it runs. */
export function runningState<T>(id: string, plugins: Plugin[] | null): T | null {
  const plugin = plugins?.find((p) => p.id === id)
  return plugin?.status === 'running' ? (plugin.state as T | null) : null
}

export interface PhoneCard {
  deviceId: string
  name: string
  /** Still in the list of paired phones. */
  paired: boolean
  connected: boolean
  lastSeen: number | null
  speaker: { listenerId: number; volume: number } | null
  webcam: boolean
  microphone: boolean
}

/** One card for each phone: connected ones first, then the earliest paired. */
export function phoneCards(
  devices: DeviceView[],
  audio: PhoneAudio | null,
  webcam: WebcamState | null,
  microphone: MicrophoneState | null,
): PhoneCard[] {
  const listeners = (audio?.listeners ?? []).filter((l) => l.kind === 'phone')
  const known = sortDevices(devices).map((d) => ({ ...d, paired: true }))
  const card = (d: (typeof known)[number]): PhoneCard => {
    const listener = listeners.find((l) => l.deviceId === d.deviceId)
    return {
      deviceId: d.deviceId,
      name: d.name,
      paired: d.paired,
      connected: d.connected,
      lastSeen: d.lastSeen,
      speaker: listener ? { listenerId: listener.id, volume: listener.volume } : null,
      webcam: webcam?.source?.deviceId === d.deviceId,
      microphone: microphone?.source?.deviceId === d.deviceId,
    }
  }
  // The list of phones may be older than what the plugins say.
  const strangers = new Map<string, string>()
  for (const phone of [...listeners, webcam?.source, microphone?.source]) {
    if (phone && !devices.some((d) => d.deviceId === phone.deviceId)) {
      strangers.set(phone.deviceId, phone.name)
    }
  }
  const extra = [...strangers].map(([deviceId, name]) => ({
    ...{ deviceId, name, paired: false },
    ...{ connected: true, pairedAt: 0, lastSeen: null },
  }))
  return [...known, ...extra].map(card)
}

/** Whether the card has a row for each feature, or is one line. */
export const isBusy = (card: PhoneCard) =>
  card.connected || card.speaker !== null || card.webcam || card.microphone

/** Whether another phone took over while `me` was starting; `before` was the source at that time. */
export const takenOver = (before: string | null, now: string | null, me: string) =>
  now !== null && now !== me && now !== before
