// The "Webcam" section's view of its plugin; see "Webcam" in protocol/PLUGINS.md.

import type { DeviceView } from './pairing'

export interface WebcamSettings {
  width: number
  height: number
  fps: number
  /** Bits per second. */
  bitrate: number
  facing: 'back' | 'front'
  mirror: boolean
}

/** The phone that sends its camera. */
export interface WebcamSource {
  deviceId: string
  name: string
  /** 0 until the phone says what it sends. */
  width: number
  height: number
  /** Measured. */
  fps: number
  /** The camera it uses; it can be switched on the phone. Null until the phone says it. */
  facing: WebcamSettings['facing'] | null
}

export interface WebcamState {
  camera: 'ready' | 'error'
  error: string | null
  source: WebcamSource | null
  /** A program has the camera open. */
  inUse: boolean
  settings: WebcamSettings
}

const RESOLUTIONS = [
  { width: 640, height: 480, bitrate: 2_000_000, label: '640 × 480' },
  { width: 1280, height: 720, bitrate: 4_000_000, label: '1280 × 720 (HD)' },
  { width: 1920, height: 1080, bitrate: 8_000_000, label: '1920 × 1080 (Full HD)' },
]
const FRAME_RATES = [15, 24, 30]

interface Option {
  value: string
  label: string
}

export const resolutionValue = (s: { width: number; height: number }) => `${s.width}x${s.height}`

/** What can be chosen, and what is set now even if it is none of these. */
function withCurrent(options: Option[], current: Option): Option[] {
  return options.some((o) => o.value === current.value) ? options : [...options, current]
}

export function resolutionOptions(settings: WebcamSettings): Option[] {
  return withCurrent(
    RESOLUTIONS.map((r) => ({ value: resolutionValue(r), label: r.label })),
    { value: resolutionValue(settings), label: `${settings.width} × ${settings.height}` },
  )
}

export function frameRateOptions(settings: WebcamSettings): Option[] {
  const option = (fps: number) => ({ value: String(fps), label: `${fps} per second` })
  return withCurrent(FRAME_RATES.map(option), option(settings.fps))
}

/** The settings with the camera that the phone really uses. */
export function shownSettings(
  settings: WebcamSettings,
  source: WebcamSource | null,
): WebcamSettings {
  return { ...settings, facing: source?.facing ?? settings.facing }
}

/** The settings with another resolution, and the bitrate that suits it. */
export function withResolution(settings: WebcamSettings, value: string): WebcamSettings {
  const chosen = RESOLUTIONS.find((r) => resolutionValue(r) === value)
  if (!chosen) return settings
  const { width, height, bitrate } = chosen
  return { ...settings, width, height, bitrate }
}

/** The phones to choose from: the connected ones, and the one that sends, in a steady order. */
export function phones(
  devices: DeviceView[],
  source: WebcamSource | null,
): { deviceId: string; name: string }[] {
  const list = devices
    .filter((d) => d.connected || d.deviceId === source?.deviceId)
    .map(({ deviceId, name }) => ({ deviceId, name }))
  if (source && !list.some((d) => d.deviceId === source.deviceId)) {
    list.push({ deviceId: source.deviceId, name: source.name })
  }
  return list.sort((a, b) => a.name.localeCompare(b.name) || a.deviceId.localeCompare(b.deviceId))
}

/** What arrives from the phone. */
export function receivedText(source: WebcamSource): string {
  if (source.width === 0) return 'Connected, waiting for the picture'
  return `Receiving ${source.width} × ${source.height}, ${source.fps} pictures per second`
}
