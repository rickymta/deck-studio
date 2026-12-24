export interface PairingView {
  uri: string
  qrSvg: string
  host: string
  port: number
  expiresInMs: number
}

/** Where phones download the Android app from this computer. */
export interface AppDownload {
  /** One link per network address, the likeliest first. */
  urls: string[]
  /** QR code of the first link. */
  qrSvg: string
}

export interface DeviceView {
  deviceId: string
  name: string
  /** Unix ms. */
  pairedAt: number
  /** Unix ms, or null if never connected. */
  lastSeen: number | null
  connected: boolean
}

export interface DevicesChanged {
  kind: 'paired' | 'connected' | 'disconnected' | 'revoked' | 'lagged'
  deviceId?: string
}

/** Countdown text: `m:ss`, rounded up to whole seconds; "expired" at or below zero. */
export function formatRemaining(ms: number): string {
  if (ms <= 0) return 'expired'
  const total = Math.ceil(ms / 1000)
  const minutes = Math.floor(total / 60)
  const seconds = total % 60
  return `${minutes}:${String(seconds).padStart(2, '0')}`
}

/** Relative "last seen" text; timestamps in the future count as "just now". */
export function formatLastSeen(lastSeen: number | null, now: number): string {
  if (lastSeen === null) return 'never'
  const diff = now - lastSeen
  if (diff < 60_000) return 'just now'
  const minutes = Math.floor(diff / 60_000)
  if (minutes < 60) return `${minutes} min ago`
  const hours = Math.floor(minutes / 60)
  if (hours < 24) return `${hours} h ago`
  const days = Math.floor(hours / 24)
  return `${days} ${days === 1 ? 'day' : 'days'} ago`
}

/** Connected devices first, then the earliest paired. Returns a new array. */
export function sortDevices<T extends { connected: boolean; pairedAt: number }>(devices: T[]): T[] {
  return [...devices].sort(
    (a, b) => Number(b.connected) - Number(a.connected) || a.pairedAt - b.pairedAt,
  )
}

/** Two-step revoke: the first click only arms a device; the call happens on confirm. */
export type PendingRevoke = string | null

export function requestRevoke(_pending: PendingRevoke, deviceId: string): PendingRevoke {
  return deviceId
}

export function cancelRevoke(): PendingRevoke {
  return null
}

export function confirmRevoke(
  pending: PendingRevoke,
  deviceId: string,
): { pending: PendingRevoke; revoke: boolean } {
  if (pending === deviceId) return { pending: null, revoke: true }
  return { pending, revoke: false }
}
