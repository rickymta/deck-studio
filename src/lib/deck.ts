// Deck model + pure editing helpers. Validation rules mirror `deckstudio-core::deck`
// so errors show before saving; the backend stays the authority.

export const BACK_ID = '__back'
export const HISTORY_CAP = 100
export const DEFAULT_FG = '#E8ECF4'

export type Face =
  | { kind: 'none' }
  | { kind: 'image'; hash: string }
  | { kind: 'glyph'; text: string }
  | { kind: 'builtin'; name: string }

export type MediaKey = 'playPause' | 'next' | 'prev' | 'mute' | 'volUp' | 'volDown'
export type PageOp = 'goto' | 'open' | 'back'
export type ObsOp = 'setScene' | 'toggleRecord' | 'toggleStream' | 'toggleMute' | 'toggleSource'
export type SystemOp = 'volume' | 'mute' | 'micMute'
export type PowerOp = 'sleep' | 'restart' | 'shutdown'
export type Metric = 'cpu' | 'ram' | 'gpu' | 'net'
export type BrightnessOp = 'up' | 'down'
export type ButtonMode = 'tap' | 'hold' | 'slider' | 'confirm'

export type ActionDef =
  | { type: 'hotkey'; chord: string }
  | { type: 'text'; text: string }
  | { type: 'launch'; target: string; args: string[] }
  | { type: 'url'; url: string }
  | { type: 'media'; key: MediaKey }
  | { type: 'sound'; hash: string; volume: number }
  | { type: 'page'; op: PageOp; target?: string | null }
  | { type: 'obs'; op: ObsOp; scene?: string | null; source?: string | null }
  | { type: 'system'; op: SystemOp }
  | {
      type: 'command'
      program: string
      args: string[]
      cwd?: string | null
      confirmed?: string | null
    }
  | { type: 'power'; op: PowerOp }
  | { type: 'monitor'; metric: Metric }
  | { type: 'timer'; minutes: number }
  | { type: 'brightness'; op: BrightnessOp }

/** Appearance while the live state is on, plus an optional explicit state source. */
export interface StateDef {
  source?: string | null
  onFace?: Face | null
  onBg?: string | null
  onLabel?: string | null
}

export interface ButtonDef {
  id: string
  slot: number
  label: string
  face: Face
  bg: string
  fg: string
  mode: ButtonMode
  action: ActionDef
  state: StateDef | null
}

export interface PageConfig {
  id: string
  name: string
  parent: string | null
  rows: number
  cols: number
  buttons: ButtonDef[]
}

export interface DeckConfig {
  version: number
  home: string
  pages: PageConfig[]
}

/** Field a placed template asks the user to fill in first. */
export type FocusField = 'scene' | 'source' | 'hotkey' | 'cwd' | 'program'

export type PresetGroup = 'office' | 'stream' | 'system' | 'meeting' | 'window' | 'dev'
export type MeetingApp = 'teams' | 'zoom' | 'meet' | 'lark' | 'zalo'

export interface Preset {
  id: string
  name: string
  group: PresetGroup
  app?: MeetingApp | null
  face: Face
  action: ActionDef
  bg: string
  mode?: ButtonMode
  state?: StateDef | null
}

export interface DeckIssue {
  message: string
  pageId?: string
  buttonId?: string
}

// ---------------------------------------------------------------- validation

const FORMAT_RANGES: [number, number][] = [
  [0x00ad, 0x00ad],
  [0x0600, 0x0605],
  [0x061c, 0x061c],
  [0x06dd, 0x06dd],
  [0x070f, 0x070f],
  [0x0890, 0x0891],
  [0x08e2, 0x08e2],
  [0x180e, 0x180e],
  [0x200b, 0x200f],
  [0x202a, 0x202e],
  [0x2060, 0x2064],
  [0x2066, 0x206f],
  [0xfeff, 0xfeff],
  [0xfff9, 0xfffb],
  [0x110bd, 0x110bd],
  [0x110cd, 0x110cd],
  [0x13430, 0x1343f],
  [0x1bca0, 0x1bca3],
  [0x1d173, 0x1d17a],
  [0xe0001, 0xe0001],
  [0xe0020, 0xe007f],
]

function isFormatChar(c: number): boolean {
  return FORMAT_RANGES.some(([a, b]) => c >= a && c <= b)
}

function glyphLen(s: string): number {
  let count = 0
  let joined = false
  let pendingFlag = false
  for (const ch of s) {
    const c = ch.codePointAt(0)!
    const attaches =
      c === 0xfe0e ||
      c === 0xfe0f ||
      (c >= 0xe0020 && c <= 0xe007f) ||
      (c >= 0x1f3fb && c <= 0x1f3ff) ||
      (c >= 0x0300 && c <= 0x036f) ||
      c === 0x20e3
    if (c === 0x200d) {
      joined = true
      continue
    }
    if (attaches || joined) {
      joined = false
      continue
    }
    if (c >= 0x1f1e6 && c <= 0x1f1ff) {
      if (pendingFlag) {
        pendingFlag = false
        continue
      }
      pendingFlag = true
    } else {
      pendingFlag = false
    }
    count++
  }
  return count
}

function glyphFormatOk(text: string): boolean {
  let inTags = false
  let prev = 0
  for (const ch of text) {
    const c = ch.codePointAt(0)!
    if (c >= 0xe0020 && c <= 0xe007e) {
      if (!(inTags || prev === 0x1f3f4)) return false
      inTags = true
    } else if (c === 0xe007f) {
      if (!inTags) return false
      inTags = false
    } else if (inTags || (c !== 0x200d && isFormatChar(c))) {
      return false
    }
    prev = c
  }
  return !inTags
}

/** Returns what is wrong with a URL, or null if it is a usable http(s) address. */
export function checkHttpUrl(url: string): string | null {
  if (/[\s\p{Cc}]/u.test(url)) return 'it contains whitespace or control characters'
  for (const ch of url) {
    if (isFormatChar(ch.codePointAt(0)!)) return 'it contains invisible formatting characters'
  }
  const lower = url.toLowerCase()
  const rest = lower.startsWith('https://')
    ? lower.slice(8)
    : lower.startsWith('http://')
      ? lower.slice(7)
      : null
  if (rest === null) return 'only http:// and https:// addresses can be opened'
  const authority = rest.split(/[/?#]/)[0]
  const at = authority.lastIndexOf('@')
  const hostPort = at >= 0 ? authority.slice(at + 1) : authority
  const host = hostPort.startsWith('[') ? hostPort.slice(1).split(']')[0] : hostPort.split(':')[0]
  return host === '' ? 'it has no host name' : null
}

const NAMED_KEYS = new Set([
  'enter',
  'return',
  'esc',
  'escape',
  'tab',
  'space',
  'backspace',
  'delete',
  'del',
  'up',
  'down',
  'left',
  'right',
  'home',
  'grave',
  'end',
  'pageup',
  'pagedown',
])
const MODIFIERS: Record<string, string> = {
  ctrl: 'ctrl',
  control: 'ctrl',
  shift: 'shift',
  alt: 'alt',
  meta: 'meta',
  win: 'meta',
  cmd: 'meta',
}

/** `null` when the chord parses (same grammar as `keys::parse_chord`), else a reason. */
export function checkChord(chord: string): string | null {
  const err = `invalid key chord ${JSON.stringify(chord)}`
  const parts = chord
    .toLowerCase()
    .split('+')
    .map((s) => s.trim())
  const last = parts[parts.length - 1]
  const seen: string[] = []
  for (const part of parts.slice(0, -1)) {
    const m = MODIFIERS[part]
    if (!m || seen.includes(m)) return err
    seen.push(m)
  }
  let key: string | null = null
  if (MODIFIERS[last]) key = MODIFIERS[last]
  else if (/^f\d+$/.test(last) && Number(last.slice(1)) >= 1 && Number(last.slice(1)) <= 24)
    key = last
  else if (NAMED_KEYS.has(last)) key = last
  else if ([...last].length === 1) key = last
  if (key === null || seen.includes(key)) return err
  return null
}

export function validateDeck(d: DeckConfig): DeckIssue[] {
  const issues: DeckIssue[] = []
  const add = (message: string, pageId?: string, buttonId?: string) =>
    issues.push({ message, pageId, buttonId })

  if (d.version !== 1) add(`unsupported deck version ${d.version} (expected 1)`)
  if (d.pages.length === 0) {
    add('deck has no pages')
    return issues
  }
  const pages = new Map<string, PageConfig>()
  for (const p of d.pages) {
    if (pages.has(p.id)) add(`duplicate page id \`${p.id}\``, p.id)
    else pages.set(p.id, p)
  }
  const home = pages.get(d.home)
  if (!home) add(`home page \`${d.home}\` does not exist`)
  else if (home.parent !== null) add(`home page \`${d.home}\` must not be a folder`, home.id)

  for (const p of d.pages) {
    if (p.parent !== null && !pages.has(p.parent)) {
      add(`page \`${p.id}\`: parent \`${p.parent}\` does not exist`, p.id)
    }
  }
  for (const p of d.pages) {
    let cur: PageConfig | undefined = p
    let cyclic = false
    for (let i = 0; i <= d.pages.length; i++) {
      const next: PageConfig | undefined = cur?.parent != null ? pages.get(cur.parent) : undefined
      if (!next) {
        cur = next
        break
      }
      cur = next
      if (cur.id === p.id) {
        cyclic = true
        break
      }
    }
    if (cyclic || cur?.parent != null) add(`page \`${p.id}\` is part of a parent cycle`, p.id)
  }

  const ids = new Set<string>()
  for (const p of d.pages) {
    const ok = (n: number) => Number.isInteger(n) && n >= 1 && n <= 8
    const gridOk = ok(p.rows) && ok(p.cols)
    if (!gridOk) add(`page \`${p.id}\`: grid ${p.rows}x${p.cols} is outside 1..=8`, p.id)
    const capacity = p.rows * p.cols
    const slots = new Set<number>()
    for (const b of p.buttons) {
      if (b.id === BACK_ID) add(`button id \`${b.id}\` is reserved`, p.id, b.id)
      else if (ids.has(b.id)) add(`duplicate button id \`${b.id}\``, p.id, b.id)
      ids.add(b.id)
      if (gridOk && b.slot >= capacity) {
        add(`page \`${p.id}\`: button \`${b.id}\` slot ${b.slot} is outside the grid`, p.id, b.id)
      }
      if (p.parent !== null && b.slot === 0) {
        add(
          `page \`${p.id}\`: slot 0 is reserved for the Back button (button \`${b.id}\`)`,
          p.id,
          b.id,
        )
      }
      if (slots.has(b.slot))
        add(`page \`${p.id}\`: slot ${b.slot} is used by more than one button`, p.id, b.id)
      slots.add(b.slot)
      if (b.mode === 'hold' && b.action.type !== 'hotkey') {
        add(`button \`${b.id}\`: hold mode requires a hotkey action`, p.id, b.id)
      }
      if (b.face.kind === 'glyph') {
        const reason = glyphReason(b.face.text)
        if (reason) add(`button \`${b.id}\`: the icon text is not allowed: ${reason}`, p.id, b.id)
      }
      validateModeAndState(b, (m) => add(m, p.id, b.id))
      validateAction(b, pages, (m) => add(m, p.id, b.id))
    }
  }
  return issues
}

export function obsRequiredFields(op: ObsOp): { scene: boolean; source: boolean } {
  switch (op) {
    case 'setScene':
      return { scene: true, source: false }
    case 'toggleRecord':
    case 'toggleStream':
      return { scene: false, source: false }
    case 'toggleMute':
      return { scene: false, source: true }
    case 'toggleSource':
      return { scene: true, source: true }
  }
}

/** First required OBS field that is empty (scene before source), or null. */
export function firstMissingObsField(a: ActionDef): 'scene' | 'source' | null {
  if (a.type !== 'obs') return null
  const need = obsRequiredFields(a.op)
  if (need.scene && !a.scene) return 'scene'
  if (need.source && !a.source) return 'source'
  return null
}

export type StateSource =
  | { kind: 'recording' }
  | { kind: 'streaming' }
  | { kind: 'sourceMuted'; name: string }
  | { kind: 'scene'; name: string }

/** Same grammar as `parse_state_source`: the name is everything after the FIRST `:`. */
export function parseStateSource(s: string): StateSource | null {
  if (s === 'obs.recording') return { kind: 'recording' }
  if (s === 'obs.streaming') return { kind: 'streaming' }
  const i = s.indexOf(':')
  if (i < 0) return null
  const kind = s.slice(0, i)
  const name = s.slice(i + 1)
  if (name === '') return null
  if (kind === 'obs.sourceMuted') return { kind: 'sourceMuted', name }
  if (kind === 'obs.scene') return { kind: 'scene', name }
  return null
}

export type StateSourceKind = 'auto' | 'recording' | 'streaming' | 'sourceMuted' | 'scene' | 'other'

/** Splits a stored `state.source` into the editor's kind + name (name may contain `:`). */
export function stateSourceKind(source: string | null | undefined): {
  kind: StateSourceKind
  name: string
} {
  if (source == null) return { kind: 'auto', name: '' }
  if (source === 'obs.recording') return { kind: 'recording', name: '' }
  if (source === 'obs.streaming') return { kind: 'streaming', name: '' }
  for (const kind of ['sourceMuted', 'scene'] as const) {
    const prefix = `obs.${kind}:`
    if (source.startsWith(prefix)) return { kind, name: source.slice(prefix.length) }
  }
  return { kind: 'other', name: source }
}

export function buildStateSource(kind: StateSourceKind, name: string): string | null {
  switch (kind) {
    case 'auto':
      return null
    case 'recording':
      return 'obs.recording'
    case 'streaming':
      return 'obs.streaming'
    case 'sourceMuted':
      return `obs.sourceMuted:${name}`
    case 'scene':
      return `obs.scene:${name}`
    case 'other':
      return name
  }
}

/** Drops empty fields; null when nothing is left (so the deck stores `state: null`). */
export function normalizeState(st: StateDef): StateDef | null {
  const out: StateDef = {}
  if (st.source != null) out.source = st.source
  if (st.onFace != null) out.onFace = st.onFace
  if (st.onBg != null && st.onBg !== '') out.onBg = st.onBg
  if (st.onLabel != null && st.onLabel !== '') out.onLabel = st.onLabel
  return Object.keys(out).length > 0 ? out : null
}

const isHexColor = (s: string) => /^#[0-9a-fA-F]{6}$/.test(s)

/** Mode a button must have after its action changed: volume locks slider, hold is hotkey-only. */
export function modeForAction(a: ActionDef, mode: ButtonMode): ButtonMode {
  if (a.type === 'system' && a.op === 'volume') return 'slider'
  if (a.type === 'power') return 'confirm'
  if (mode === 'slider' || mode === 'confirm') return 'tap'
  if (mode === 'hold' && a.type !== 'hotkey') return 'tap'
  return mode
}

/** State patch merged onto the current state; null when nothing is left. */
export function mergeState(cur: StateDef | null, patch: Partial<StateDef>): StateDef | null {
  return normalizeState({ ...cur, ...patch })
}

/** Patch for switching a button's action: fixes the mode and drops a state source a slider cannot have. */
export function changeAction(b: ButtonDef, action: ActionDef): Partial<ButtonDef> {
  const mode = modeForAction(action, b.mode)
  if (mode === 'slider' && b.state?.source != null) {
    return { action, mode, state: mergeState(b.state, { source: null }) }
  }
  return { action, mode }
}

function glyphReason(text: string): string | null {
  if (!glyphFormatOk(text)) return 'it contains invisible formatting characters'
  if (glyphLen(text) < 1 || glyphLen(text) > 4) return 'it must be 1 to 4 characters'
  if ([...text].length > 32) return 'it is too long'
  return null
}

function validateModeAndState(b: ButtonDef, add: (m: string) => void) {
  const isVolume = b.action.type === 'system' && b.action.op === 'volume'
  if (b.mode === 'slider' && !isVolume) {
    add(`button \`${b.id}\`: slider mode requires the system volume action`)
    return
  }
  if (isVolume && b.mode !== 'slider') {
    add(`button \`${b.id}\`: the system volume action requires slider mode`)
    return
  }
  const isPower = b.action.type === 'power'
  if (isPower && b.mode !== 'confirm') {
    add(`button \`${b.id}\`: a power action requires confirm mode`)
    return
  }
  if (b.mode === 'confirm' && !isPower) {
    add(`button \`${b.id}\`: confirm mode requires a power action`)
    return
  }
  const st = b.state
  if (!st) return
  if (st.source != null) {
    if (b.mode === 'slider') {
      add(`button \`${b.id}\`: a slider button cannot have a state source`)
      return
    }
    if (b.action.type === 'system') {
      add(`button \`${b.id}\`: a system button has its own state and cannot have a state source`)
      return
    }
    if (parseStateSource(st.source) === null) {
      add(`button \`${b.id}\`: state source \`${st.source}\` is not valid`)
      return
    }
  }
  if (st.onFace?.kind === 'glyph') {
    const reason = glyphReason(st.onFace.text)
    if (reason) {
      add(`button \`${b.id}\`: the icon text is not allowed: ${reason}`)
      return
    }
  }
  if (st.onBg != null && !isHexColor(st.onBg)) {
    add(`button \`${b.id}\`: state color \`${st.onBg}\` must look like #RRGGBB`)
  }
}

function validateAction(b: ButtonDef, pages: Map<string, PageConfig>, add: (m: string) => void) {
  const a = b.action
  switch (a.type) {
    case 'hotkey': {
      if (a.chord.trim() === '') {
        add(`button \`${b.id}\`: record a shortcut first`)
        break
      }
      const reason = checkChord(a.chord)
      if (reason) add(`button \`${b.id}\`: invalid hotkey \`${a.chord}\`: ${reason}`)
      break
    }
    case 'url': {
      const reason = checkHttpUrl(a.url)
      if (reason) add(`button \`${b.id}\`: URL \`${a.url}\` is not allowed: ${reason}`)
      break
    }
    case 'launch':
      if (a.target.trim() === '') add(`button \`${b.id}\`: launch target is empty`)
      break
    case 'sound':
      if (a.hash === '') add(`button \`${b.id}\`: choose a sound file`)
      if (a.volume > 100) add(`button \`${b.id}\`: sound volume ${a.volume} is above 100`)
      break
    case 'page': {
      if (a.op === 'back') {
        if (a.target != null) add(`button \`${b.id}\`: \`back\` must not have a target`)
        break
      }
      if (a.target == null) {
        add(`button \`${b.id}\`: page action needs a target`)
        break
      }
      const dest = pages.get(a.target)
      if (!dest) add(`button \`${b.id}\`: target page \`${a.target}\` does not exist`)
      else if (a.op === 'open' && dest.parent === null) {
        add(`button \`${b.id}\`: \`open\` target \`${a.target}\` is not a folder`)
      }
      break
    }
    case 'obs': {
      const missing = firstMissingObsField(a)
      if (missing) add(`button \`${b.id}\`: OBS action needs \`${missing}\``)
      break
    }
    case 'command':
      if (a.program.trim() === '') add(`button \`${b.id}\`: command program is empty`)
      if (a.cwd != null && a.cwd.trim() === '') add(`button \`${b.id}\`: choose a folder first`)
      break
    case 'timer':
      if (!Number.isInteger(a.minutes) || a.minutes < 1 || a.minutes > 180) {
        add(`button \`${b.id}\`: timer minutes ${a.minutes} must be 1 to 180`)
      }
      break
    default:
      break
  }
}

// -------------------------------------------------------------------- chords

const CODE_PUNCT: Record<string, string> = {
  Minus: '-',
  Equal: '=',
  BracketLeft: '[',
  BracketRight: ']',
  Backslash: '\\',
  Semicolon: ';',
  Quote: "'",
  Backquote: '`',
  Comma: ',',
  Period: '.',
  Slash: '/',
}
const NAMED_EVENT_KEYS: Record<string, string> = {
  ' ': 'space',
  Enter: 'enter',
  Escape: 'esc',
  Tab: 'tab',
  Backspace: 'backspace',
  Delete: 'delete',
  ArrowUp: 'up',
  ArrowDown: 'down',
  ArrowLeft: 'left',
  ArrowRight: 'right',
  Home: 'home',
  End: 'end',
  PageUp: 'pageup',
  PageDown: 'pagedown',
}

export interface KeyEventLike {
  key: string
  code: string
  ctrlKey: boolean
  altKey: boolean
  shiftKey: boolean
  metaKey: boolean
}

/** Chord text for a keydown (`ctrl+shift+m`), or null while only modifiers are down. */
export function chordFromKeyEvent(e: KeyEventLike): string | null {
  let key: string | null = null
  const fn = /^F(\d{1,2})$/.exec(e.key)
  if (fn && Number(fn[1]) >= 1 && Number(fn[1]) <= 24) key = `f${Number(fn[1])}`
  else if (NAMED_EVENT_KEYS[e.key]) key = NAMED_EVENT_KEYS[e.key]
  else if (/^Key[A-Z]$/.test(e.code)) key = e.code.slice(3).toLowerCase()
  else if (/^Digit\d$/.test(e.code)) key = e.code.slice(5)
  else if (CODE_PUNCT[e.code]) key = CODE_PUNCT[e.code]
  else if ([...e.key].length === 1) key = e.key.toLowerCase()
  if (key === null) return null
  const mods = [
    e.ctrlKey && 'ctrl',
    e.altKey && 'alt',
    e.shiftKey && 'shift',
    e.metaKey && 'meta',
  ].filter(Boolean) as string[]
  return [...mods, key].join('+')
}

// ------------------------------------------------------------------- editing

export const findPage = (d: DeckConfig, id: string): PageConfig | undefined =>
  d.pages.find((p) => p.id === id)

const isFolder = (p: PageConfig) => p.parent !== null

function mapPage(d: DeckConfig, pageId: string, f: (p: PageConfig) => PageConfig): DeckConfig {
  return { ...d, pages: d.pages.map((p) => (p.id === pageId ? f(p) : p)) }
}

function slotAllowed(p: PageConfig, slot: number): boolean {
  return (
    Number.isInteger(slot) && slot >= 0 && slot < p.rows * p.cols && !(isFolder(p) && slot === 0)
  )
}

export function allButtonIds(d: DeckConfig): Set<string> {
  return new Set(d.pages.flatMap((p) => p.buttons.map((b) => b.id)))
}

/** Smallest unused id derived from `base` (trailing `-n` stripped). Never `__back`. */
export function freshId(taken: Set<string>, base: string): string {
  const stem = base.replace(/-\d+$/, '').replace(/^_+/, '') || 'btn'
  for (let n = 1; ; n++) {
    const id = n === 1 ? stem : `${stem}-${n}`
    if (!taken.has(id) && id !== BACK_ID) return id
  }
}

/** Puts `b` at `slot` (replacing what is there) with a fresh, deck-unique id. Returns `d` if the slot is not usable. */
export function placeButton(d: DeckConfig, pageId: string, slot: number, b: ButtonDef): DeckConfig {
  const page = findPage(d, pageId)
  if (!page || !slotAllowed(page, slot)) return d
  const replaced = page.buttons.find((x) => x.slot === slot)
  const taken = allButtonIds(d)
  if (replaced) taken.delete(replaced.id)
  const placed: ButtonDef = { ...b, id: freshId(taken, b.id), slot }
  return mapPage(d, pageId, (p) => ({
    ...p,
    buttons: [...p.buttons.filter((x) => x.slot !== slot), placed],
  }))
}

export function removeButton(d: DeckConfig, pageId: string, slot: number): DeckConfig {
  return mapPage(d, pageId, (p) => ({ ...p, buttons: p.buttons.filter((b) => b.slot !== slot) }))
}

/** Moves a button; swaps with the button at the destination if there is one. */
export function moveButton(d: DeckConfig, pageId: string, from: number, to: number): DeckConfig {
  const page = findPage(d, pageId)
  if (!page || from === to || !slotAllowed(page, to)) return d
  const src = page.buttons.find((b) => b.slot === from)
  if (!src) return d
  return mapPage(d, pageId, (p) => ({
    ...p,
    buttons: p.buttons.map((b) =>
      b === src ? { ...b, slot: to } : b.slot === to ? { ...b, slot: from } : b,
    ),
  }))
}

/** Copies the button at `from` to an empty-or-replaced `to` with a new id. */
export function copyButton(d: DeckConfig, pageId: string, from: number, to: number): DeckConfig {
  const src = findPage(d, pageId)?.buttons.find((b) => b.slot === from)
  return src && from !== to ? placeButton(d, pageId, to, src) : d
}

export function updateButton(
  d: DeckConfig,
  pageId: string,
  slot: number,
  patch: Partial<ButtonDef>,
): DeckConfig {
  return mapPage(d, pageId, (p) => ({
    ...p,
    buttons: p.buttons.map((b) =>
      b.slot === slot ? { ...b, ...patch, id: b.id, slot: b.slot } : b,
    ),
  }))
}

function descendants(d: DeckConfig, pageId: string): Set<string> {
  const out = new Set<string>()
  let grew = true
  while (grew) {
    grew = false
    for (const p of d.pages) {
      if (p.parent !== null && (p.parent === pageId || out.has(p.parent)) && !out.has(p.id)) {
        out.add(p.id)
        grew = true
      }
    }
  }
  return out
}

export function reparentPage(
  d: DeckConfig,
  pageId: string,
  parent: string | null,
): DeckConfig | DeckIssue {
  const page = findPage(d, pageId)
  if (!page) return { message: `page \`${pageId}\` does not exist`, pageId }
  if (parent === page.parent) return d
  if (parent !== null) {
    if (!findPage(d, parent)) return { message: `parent \`${parent}\` does not exist`, pageId }
    if (parent === pageId || descendants(d, pageId).has(parent)) {
      return { message: `Cannot move \`${page.name}\` into itself or one of its folders`, pageId }
    }
    if (pageId === d.home) {
      return { message: 'The home page cannot be moved into a folder', pageId }
    }
    if (page.buttons.some((b) => b.slot === 0)) {
      return {
        message: `Slot 0 is reserved for the Back button on folders: move or remove the button in slot 0 of \`${page.name}\` first`,
        pageId,
      }
    }
  }
  return mapPage(d, pageId, (p) => ({ ...p, parent }))
}

export function setGrid(
  d: DeckConfig,
  pageId: string,
  rows: number,
  cols: number,
): DeckConfig | DeckIssue {
  const page = findPage(d, pageId)
  if (!page) return { message: `page \`${pageId}\` does not exist`, pageId }
  const ok = (n: number) => Number.isInteger(n) && n >= 1 && n <= 8
  if (!ok(rows) || !ok(cols))
    return { message: 'The grid must be 1 to 8 rows by 1 to 8 columns', pageId }
  const cap = rows * cols
  const out = page.buttons.find((b) => b.slot >= cap)
  if (out) {
    return {
      message: `Cannot shrink the grid: button \`${out.label || out.id}\` is in slot ${out.slot}`,
      pageId,
      buttonId: out.id,
    }
  }
  return mapPage(d, pageId, (p) => ({ ...p, rows, cols }))
}

export function addPage(
  d: DeckConfig,
  parent: string | null,
  name: string,
): { deck: DeckConfig; id: string } {
  const taken = new Set(d.pages.map((p) => p.id))
  const id = freshId(taken, parent === null ? 'page' : 'folder')
  const page: PageConfig = { id, name, parent, rows: 2, cols: 3, buttons: [] }
  return { deck: { ...d, pages: [...d.pages, page] }, id }
}

/** Removes a page and its sub-folders. The home page cannot be deleted. */
export function deletePage(d: DeckConfig, pageId: string): DeckConfig | DeckIssue {
  if (pageId === d.home) return { message: 'The home page cannot be deleted', pageId }
  const gone = descendants(d, pageId)
  gone.add(pageId)
  return { ...d, pages: d.pages.filter((p) => !gone.has(p.id)) }
}

export function renamePage(d: DeckConfig, pageId: string, name: string): DeckConfig {
  return mapPage(d, pageId, (p) => ({ ...p, name }))
}

export function setHome(d: DeckConfig, pageId: string): DeckConfig | DeckIssue {
  const p = findPage(d, pageId)
  if (!p) return { message: `page \`${pageId}\` does not exist`, pageId }
  if (p.parent !== null) return { message: 'A folder cannot be the home page', pageId }
  return { ...d, home: pageId }
}

export function isIssue(r: DeckConfig | DeckIssue): r is DeckIssue {
  return 'message' in r
}

// -------------------------------------------------------------------- presets

export type MeetingFilter = 'all' | 'generic' | MeetingApp

export const MEETING_FILTERS: { value: MeetingFilter; label: string }[] = [
  { value: 'all', label: 'All' },
  { value: 'teams', label: 'Teams' },
  { value: 'zoom', label: 'Zoom' },
  { value: 'meet', label: 'Google Meet' },
  { value: 'lark', label: 'Lark' },
  { value: 'zalo', label: 'Zalo' },
  { value: 'generic', label: 'Generic' },
]

/** `app` only narrows the meeting group; `generic` = presets without an app. */
export function filterPresets(
  p: Preset[],
  group: PresetGroup,
  q: string,
  app: MeetingFilter = 'all',
): Preset[] {
  const needle = q.trim().toLowerCase()
  return p.filter(
    (x) =>
      x.group === group &&
      (group !== 'meeting' ||
        app === 'all' ||
        (app === 'generic' ? x.app == null : x.app === app)) &&
      (needle === '' ||
        x.name.toLowerCase().includes(needle) ||
        x.id.toLowerCase().includes(needle)),
  )
}

/** Field of a freshly placed empty template the user must fill in next, if any. */
export function firstMissingTemplateField(a: ActionDef): 'hotkey' | 'cwd' | 'program' | null {
  if (a.type === 'hotkey' && a.chord.trim() === '') return 'hotkey'
  if (a.type === 'command') {
    if (a.program.trim() === '') return 'program'
    if (a.cwd != null && a.cwd.trim() === '') return 'cwd'
  }
  return null
}

/** Hex SHA-256 of `JSON.stringify([program, args, cwd ?? null])`; identical to Rust `command_hash`. */
export async function commandHash(
  program: string,
  args: string[],
  cwd?: string | null,
): Promise<string> {
  const canon = JSON.stringify([program, args, cwd ?? null])
  const digest = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(canon))
  return [...new Uint8Array(digest)].map((b) => b.toString(16).padStart(2, '0')).join('')
}

export function buttonFromPreset(p: Preset): ButtonDef {
  return {
    id: p.id,
    slot: 0,
    label: p.name,
    face: p.face,
    bg: p.bg,
    fg: DEFAULT_FG,
    mode: p.mode ?? 'tap',
    action: p.action,
    state: p.state ?? null,
  }
}

/** Stable JSON: sorted keys, null/undefined fields dropped, so backend and local copies compare equal. */
export function canonical(v: unknown): string {
  const norm = (x: unknown): unknown => {
    if (Array.isArray(x)) return x.map(norm)
    if (x && typeof x === 'object') {
      const o: Record<string, unknown> = {}
      for (const k of Object.keys(x as object).sort()) {
        const val = (x as Record<string, unknown>)[k]
        if (val !== null && val !== undefined) o[k] = norm(val)
      }
      return o
    }
    return x
  }
  return JSON.stringify(norm(v))
}

// -------------------------------------------------------------------- history

export class History {
  private stack: DeckConfig[] = []
  private index = -1
  private lastKey: string | null = null

  /** Records a new state. Pushes with the same `coalesceKey` in a row replace the top entry. */
  push(d: DeckConfig, coalesceKey?: string): void {
    if (
      coalesceKey &&
      coalesceKey === this.lastKey &&
      this.index === this.stack.length - 1 &&
      this.index > 0
    ) {
      this.stack[this.index] = d
      return
    }
    this.stack = this.stack.slice(0, this.index + 1)
    this.stack.push(d)
    if (this.stack.length > HISTORY_CAP) this.stack.shift()
    this.index = this.stack.length - 1
    this.lastKey = coalesceKey ?? null
  }

  undo(): DeckConfig | null {
    if (!this.canUndo) return null
    this.lastKey = null
    return this.stack[--this.index]
  }

  redo(): DeckConfig | null {
    if (!this.canRedo) return null
    this.lastKey = null
    return this.stack[++this.index]
  }

  get canUndo(): boolean {
    return this.index > 0
  }

  get canRedo(): boolean {
    return this.index >= 0 && this.index < this.stack.length - 1
  }

  reset(d: DeckConfig): void {
    this.stack = [d]
    this.index = 0
    this.lastKey = null
  }
}

export const ACTION_TYPES: { type: ActionDef['type']; label: string }[] = [
  { type: 'hotkey', label: 'Hotkey' },
  { type: 'text', label: 'Type text' },
  { type: 'launch', label: 'Launch app / file' },
  { type: 'url', label: 'Open URL' },
  { type: 'media', label: 'Media key' },
  { type: 'sound', label: 'Play sound' },
  { type: 'page', label: 'Page / folder' },
  { type: 'obs', label: 'OBS' },
  { type: 'system', label: 'System audio' },
  { type: 'command', label: 'Run command' },
  { type: 'power', label: 'Power (sleep / restart / shut down)' },
  { type: 'monitor', label: 'System monitor' },
  { type: 'timer', label: 'Timer (Pomodoro)' },
  { type: 'brightness', label: 'Screen brightness' },
]

export function defaultAction(type: ActionDef['type'], deck: DeckConfig): ActionDef {
  switch (type) {
    case 'hotkey':
      return { type, chord: '' }
    case 'text':
      return { type, text: '' }
    case 'launch':
      return { type, target: '', args: [] }
    case 'url':
      return { type, url: 'https://' }
    case 'media':
      return { type, key: 'playPause' }
    case 'sound':
      return { type, hash: '', volume: 100 }
    case 'page':
      return { type, op: 'goto', target: deck.home }
    case 'obs':
      return { type, op: 'toggleRecord' }
    case 'system':
      return { type, op: 'mute' }
    case 'command':
      return { type, program: '', args: [] }
    case 'power':
      return { type, op: 'sleep' }
    case 'monitor':
      return { type, metric: 'cpu' }
    case 'timer':
      return { type, minutes: 25 }
    case 'brightness':
      return { type, op: 'up' }
  }
}

export type RemoteAction = 'ignore' | 'reload' | 'conflict'

/**
 * What to do when `deck-changed` fires and the stored deck (canonical JSON) was read.
 * Our own save emits the event before `save_deck` returns, so a deck equal to the one being
 * saved (or to the baseline) is never a foreign change.
 */
export function classifyRemote(
  remote: string,
  baseline: string,
  pendingSave: string | null,
  dirty: boolean,
  lastSaved: string | null = null,
): RemoteAction {
  if (remote === baseline || remote === pendingSave || remote === lastSaved) return 'ignore'
  return dirty ? 'conflict' : 'reload'
}

export function updateButtonById(
  d: DeckConfig,
  pageId: string,
  buttonId: string,
  patch: Partial<ButtonDef> | ((b: ButtonDef) => Partial<ButtonDef>),
): DeckConfig {
  const b = findPage(d, pageId)?.buttons.find((x) => x.id === buttonId)
  if (!b) return d
  return updateButton(d, pageId, b.slot, typeof patch === 'function' ? patch(b) : patch)
}

/** A request to open a page of the deck in the button editor, on one of its slots if given. */
export interface DeckTarget {
  pageId: string
  slot: number | null
}

/** The page a button grid shows for its `page` option: the home page when empty or gone. */
export const deckPageOf = (deck: DeckConfig, id: string) =>
  deck.pages.find((p) => p.id === id) ?? deck.pages.find((p) => p.id === deck.home)

/** Choices for the `page` option of a button grid; `current` stays listed when it is gone. */
export function deckPageChoices(deck: DeckConfig | null, current: string) {
  const pages = deck?.pages ?? []
  const home = pages.find((p) => p.id === deck?.home)
  const choices = [
    { value: '', label: home ? `Home page (${home.name})` : 'Home page' },
    ...pages.filter((p) => p !== home).map((p) => ({ value: p.id, label: p.name })),
  ]
  if (deck && current === deck.home) choices[0].value = current
  else if (!choices.some((c) => c.value === current))
    choices.push({ value: current, label: deck ? `${current} (missing)` : current })
  return choices
}
