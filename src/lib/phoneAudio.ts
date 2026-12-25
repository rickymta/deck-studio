// The "Phone audio" section's view of the agent; mirrors src-tauri/src/phone_audio_cmd.rs.

export type Listener =
  | { kind: 'phone'; id: number; deviceId: string; name: string; volume: number }
  | { kind: 'browser'; id: number; ip: string }

export interface IdlePhone {
  deviceId: string
  name: string
}

export interface PhoneAudio {
  supported: boolean
  /** Why the sound cannot be captured right now, if so. */
  error: string | null
  listeners: Listener[]
  /** Connected phones that do not play yet. */
  idlePhones: IdlePhone[]
  /** Links to listen in a browser; null while that is off. */
  browser: { urls: string[]; qrSvg: string | null } | null
  /** Phones play one browser tab instead of the whole computer. */
  tabShared: boolean
}

export type BrowserId = 'chrome' | 'edge' | 'chromium' | 'safari' | 'firefox'

/** A browser on this computer; mirrors src-tauri/src/browsers.rs. */
export interface TabBrowser {
  id: BrowserId
  /** Whether a page in it can get at the sound of a tab. */
  sharesTabSound: boolean
}

export const BROWSER_NAME: Record<BrowserId, string> = {
  chrome: 'Chrome',
  edge: 'Edge',
  chromium: 'Chromium',
  safari: 'Safari',
  firefox: 'Firefox',
}

/** Why some of the browsers cannot be used; null when all can. */
export function browsersNote(browsers: TabBrowser[]): string | null {
  const names = browsers.filter((b) => !b.sharesTabSound).map((b) => BROWSER_NAME[b.id])
  if (names.length === 0) return null
  return `${names.join(' and ')} cannot share the sound of a tab yet.`
}

export function listenerName(l: Listener): string {
  return l.kind === 'phone' ? l.name : `Browser at ${l.ip}`
}

/** What everyone who listens hears right now. */
export function sourceText(audio: PhoneAudio): string {
  if (audio.tabShared) return 'Playing: one browser tab'
  return 'Playing: everything this computer plays'
}
