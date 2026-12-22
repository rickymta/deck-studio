import { invoke } from '@tauri-apps/api/core'
import { open } from '@tauri-apps/plugin-dialog'
import type { ActionDef, DeckConfig, Face, PowerOp, Preset } from './deck'

export interface BuiltinIcon {
  name: string
  hash: string
}

export const getDeck = () => invoke<DeckConfig>('get_deck')
export const saveDeck = (deck: DeckConfig) => invoke<void>('save_deck', { deck })
export const importIcon = (path: string) => invoke<string>('import_icon', { path })
export const importSound = (path: string) => invoke<string>('import_sound', { path })
export const listPresets = () => invoke<Preset[]>('list_presets')
export const runAction = (action: ActionDef) => invoke<number | null>('run_action', { action })
export interface CommandOutput {
  exitCode: number
  lines: string[]
}
export const confirmCommand = (buttonId: string) =>
  invoke<DeckConfig>('confirm_command', { buttonId })
export const commandOutput = (buttonId: string) =>
  invoke<CommandOutput | null>('command_output', { buttonId })
export const runPowerConfirmed = (op: PowerOp) => invoke<void>('run_power_confirmed', { op })

const iconCache = new Map<string, Promise<string>>()
let builtins: Promise<BuiltinIcon[]> | null = null

/** `data:` URL of an icon (user or built-in hash). Cached; failures are not cached. */
export function iconDataUrl(hash: string): Promise<string> {
  let p = iconCache.get(hash)
  if (!p) {
    p = invoke<string>('icon_data', { hash }).then((b64) => `data:image/png;base64,${b64}`)
    p.catch(() => iconCache.delete(hash))
    iconCache.set(hash, p)
  }
  return p
}

export function builtinIcons(): Promise<BuiltinIcon[]> {
  if (!builtins) {
    builtins = invoke<BuiltinIcon[]>('builtin_icons')
    builtins.catch(() => {
      builtins = null
    })
  }
  return builtins
}

/** Hash to render for a face, or null when it has no picture. */
export async function faceHash(face: Face): Promise<string | null> {
  if (face.kind === 'image') return face.hash
  if (face.kind === 'builtin') {
    const list = await builtinIcons()
    return list.find((i) => i.name === face.name)?.hash ?? null
  }
  return null
}

export const IMAGE_FILTER = [{ name: 'Images', extensions: ['png', 'jpg', 'jpeg', 'webp'] }]
export const SOUND_FILTER = [{ name: 'Sounds', extensions: ['wav', 'mp3', 'ogg'] }]

/** Opens the native file picker; null when cancelled. */
export async function pickFile(
  filters?: { name: string; extensions: string[] }[],
): Promise<string | null> {
  const r = await open({ multiple: false, directory: false, filters })
  return typeof r === 'string' ? r : null
}

/** Opens the native folder picker; null when cancelled. */
export async function pickFolder(): Promise<string | null> {
  const r = await open({ multiple: false, directory: true })
  return typeof r === 'string' ? r : null
}

export const isWindows = () =>
  /^win/i.test(navigator.platform) || /windows/i.test(navigator.userAgent)
export const isMac = () => /mac/i.test(navigator.platform || navigator.userAgent)
export const isLinux = () => /linux/i.test(navigator.platform || navigator.userAgent)
