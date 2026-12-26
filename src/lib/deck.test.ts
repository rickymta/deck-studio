import { describe, expect, it } from 'vitest'
import {
  canonical,
  commandHash,
  firstMissingTemplateField,
  classifyRemote,
  updateButtonById,
  chordFromKeyEvent,
  buttonFromPreset,
  defaultAction,
  firstMissingObsField,
  modeForAction,
  normalizeState,
  changeAction,
  mergeState,
  stateSourceKind,
  buildStateSource,
  obsRequiredFields,
  parseStateSource,
  filterPresets,
  History,
  moveButton,
  placeButton,
  removeButton,
  reparentPage,
  setGrid,
  validateDeck,
  deckPageChoices,
  deckPageOf,
  type ActionDef,
  type ButtonDef,
  type DeckConfig,
  type Preset,
} from './deck'

const btn = (id: string, slot: number, over: Partial<ButtonDef> = {}): ButtonDef => ({
  id,
  slot,
  label: id,
  face: { kind: 'none' },
  bg: '#1F2937',
  fg: '#E8ECF4',
  mode: 'tap',
  action: { type: 'text', text: 'hi' },
  state: null,
  ...over,
})

const deck = (): DeckConfig => ({
  version: 1,
  home: 'main',
  pages: [
    {
      id: 'main',
      name: 'Main',
      parent: null,
      rows: 2,
      cols: 3,
      buttons: [btn('a', 0), btn('b', 1)],
    },
    { id: 'f1', name: 'Folder', parent: 'main', rows: 2, cols: 3, buttons: [btn('c', 1)] },
    { id: 'f2', name: 'Sub', parent: 'f1', rows: 2, cols: 3, buttons: [] },
  ],
})

const msgs = (d: DeckConfig) => validateDeck(d).map((i) => i.message)

describe('validateDeck', () => {
  it('accepts a good deck', () => {
    expect(validateDeck(deck())).toEqual([])
  })

  it('flags duplicate ids across pages, duplicate slots, slot out of range', () => {
    const d = deck()
    d.pages[1].buttons.push(btn('a', 2))
    d.pages[0].buttons.push(btn('x', 1))
    d.pages[0].buttons.push(btn('y', 9))
    const m = msgs(d)
    expect(m).toContain('duplicate button id `a`')
    expect(m.some((x) => x.includes('slot 1 is used by more than one button'))).toBe(true)
    expect(m.some((x) => x.includes('button `y` slot 9 is outside the grid'))).toBe(true)
  })

  it('reserves slot 0 on folders and the __back id', () => {
    const d = deck()
    d.pages[1].buttons.push(btn('z', 0))
    d.pages[0].buttons.push(btn('__back', 5))
    const m = msgs(d)
    expect(m.some((x) => x.includes('slot 0 is reserved for the Back button (button `z`)'))).toBe(
      true,
    )
    expect(m).toContain('button id `__back` is reserved')
  })

  it('checks grid size, hold mode, url, glyph, volume, chord', () => {
    const d = deck()
    d.pages[0].rows = 9
    d.pages[0].buttons = [
      btn('h', 0, { mode: 'hold' }),
      btn('u', 1, { action: { type: 'url', url: 'javascript:alert(1)' } }),
      btn('g', 2, { face: { kind: 'glyph', text: 'abcde' } }),
      btn('v', 3, { action: { type: 'sound', hash: 'abc', volume: 101 } }),
      btn('k', 4, { action: { type: 'hotkey', chord: 'ctrl+' } }),
    ]
    const m = msgs(d)
    expect(m.some((x) => x.includes('grid 9x3 is outside 1..=8'))).toBe(true)
    expect(m).toContain('button `h`: hold mode requires a hotkey action')
    expect(m.some((x) => x.startsWith('button `u`: URL'))).toBe(true)
    expect(m.some((x) => x.startsWith('button `g`: the icon text is not allowed'))).toBe(true)
    expect(m).toContain('button `v`: sound volume 101 is above 100')
    expect(m.some((x) => x.startsWith('button `k`: invalid hotkey'))).toBe(true)
  })

  it('flags an empty sound hash with the same message as the backend', () => {
    const d = deck()
    d.pages[0].buttons[0] = btn('a', 0, { action: { type: 'sound', hash: '', volume: 80 } })
    expect(msgs(d)).toContain('button `a`: choose a sound file')
  })

  it('accepts https URLs and flags http without a host', () => {
    const d = deck()
    d.pages[0].buttons = [
      btn('ok', 0, { action: { type: 'url', url: 'https://example.com/x?y=1' } }),
      btn('bad', 1, { action: { type: 'url', url: 'https://' } }),
    ]
    const m = msgs(d)
    expect(m.some((x) => x.startsWith('button `ok`'))).toBe(false)
    expect(m.some((x) => x.startsWith('button `bad`'))).toBe(true)
  })

  it('checks page actions', () => {
    const d = deck()
    d.pages[0].buttons = [
      btn('p1', 0, { action: { type: 'page', op: 'goto', target: 'nope' } }),
      btn('p2', 1, { action: { type: 'page', op: 'open', target: 'main' } }),
      btn('p3', 2, { action: { type: 'page', op: 'goto', target: null } }),
      btn('p4', 3, { action: { type: 'page', op: 'back', target: 'main' } }),
      btn('p5', 4, { action: { type: 'page', op: 'open', target: 'f1' } }),
    ]
    const m = msgs(d)
    expect(m).toContain('button `p1`: target page `nope` does not exist')
    expect(m).toContain('button `p2`: `open` target `main` is not a folder')
    expect(m).toContain('button `p3`: page action needs a target')
    expect(m).toContain('button `p4`: `back` must not have a target')
    expect(m.some((x) => x.startsWith('button `p5`'))).toBe(false)
  })

  it('checks home, parents and cycles', () => {
    const d = deck()
    d.home = 'f1'
    expect(msgs(d)).toContain('home page `f1` must not be a folder')
    const e = deck()
    e.pages[0].parent = 'f2'
    expect(msgs(e).some((x) => x.includes('parent cycle'))).toBe(true)
    const f = deck()
    f.pages[1].parent = 'ghost'
    expect(msgs(f)).toContain('page `f1`: parent `ghost` does not exist')
  })

  it('names the page and button on each issue', () => {
    const d = deck()
    d.pages[1].buttons[0].mode = 'hold'
    const [issue] = validateDeck(d)
    expect(issue.pageId).toBe('f1')
    expect(issue.buttonId).toBe('c')
  })
})

describe('placeButton', () => {
  it('adds a button at an empty slot with a fresh unique id', () => {
    const d = placeButton(deck(), 'main', 4, btn('a', 0))
    const added = d.pages[0].buttons.find((b) => b.slot === 4)!
    expect(added.id).not.toBe('a')
    const ids = d.pages.flatMap((p) => p.buttons.map((b) => b.id))
    expect(new Set(ids).size).toBe(ids.length)
  })

  it('replaces the button at the slot', () => {
    const d = placeButton(deck(), 'main', 0, btn('new', 9, { label: 'New' }))
    expect(d.pages[0].buttons).toHaveLength(2)
    const b = d.pages[0].buttons.find((x) => x.slot === 0)!
    expect(b.label).toBe('New')
    expect(b.slot).toBe(0)
  })

  it('never reuses an id taken on another page and does not mutate the input', () => {
    const src = deck()
    const d = placeButton(src, 'f2', 3, btn('c', 0))
    expect(src.pages[2].buttons).toHaveLength(0)
    const id = d.pages[2].buttons[0].id
    expect(id).not.toBe('c')
    const again = placeButton(d, 'f2', 4, btn('c', 0))
    expect(new Set(again.pages[2].buttons.map((b) => b.id)).size).toBe(2)
  })

  it('refuses slot 0 on a folder and out-of-range slots', () => {
    const src = deck()
    expect(placeButton(src, 'f1', 0, btn('q', 0))).toBe(src)
    expect(placeButton(src, 'main', 6, btn('q', 0))).toBe(src)
  })
})

describe('moveButton / removeButton', () => {
  it('moves into an empty slot', () => {
    const d = moveButton(deck(), 'main', 0, 5)
    expect(d.pages[0].buttons.find((b) => b.id === 'a')!.slot).toBe(5)
  })

  it('swaps when the target slot is occupied', () => {
    const d = moveButton(deck(), 'main', 0, 1)
    expect(d.pages[0].buttons.find((b) => b.id === 'a')!.slot).toBe(1)
    expect(d.pages[0].buttons.find((b) => b.id === 'b')!.slot).toBe(0)
  })

  it('does not touch slot 0 on folders', () => {
    const src = deck()
    expect(moveButton(src, 'f1', 1, 0)).toBe(src)
  })

  it('is a no-op for an empty source or the same slot', () => {
    const src = deck()
    expect(moveButton(src, 'main', 4, 5)).toBe(src)
    expect(moveButton(src, 'main', 0, 0)).toBe(src)
  })

  it('removes a button', () => {
    expect(removeButton(deck(), 'main', 0).pages[0].buttons.map((b) => b.id)).toEqual(['b'])
  })
})

describe('reparentPage', () => {
  it('moves a folder under another page', () => {
    const r = reparentPage(deck(), 'f2', 'main') as DeckConfig
    expect(r.pages[2].parent).toBe('main')
  })

  it('blocks self and descendant parents (cycles)', () => {
    expect(reparentPage(deck(), 'f1', 'f1')).toHaveProperty('message')
    expect(reparentPage(deck(), 'f1', 'f2')).toHaveProperty('message')
    expect(reparentPage(deck(), 'main', 'f2')).toHaveProperty('message')
  })

  it('blocks a page with a button in slot 0 from becoming a folder', () => {
    const r = reparentPage(deck(), 'main', null)
    expect(r).not.toHaveProperty('message')
    const d = deck()
    d.pages.push({ id: 'p2', name: 'P2', parent: null, rows: 1, cols: 2, buttons: [btn('z', 0)] })
    const bad = reparentPage(d, 'p2', 'main')
    expect(bad).toHaveProperty('message')
  })

  it('blocks making home a folder and unknown parents', () => {
    expect(reparentPage(deck(), 'main', 'f1')).toHaveProperty('message')
    expect(reparentPage(deck(), 'f1', 'ghost')).toHaveProperty('message')
  })
})

describe('setGrid', () => {
  it('resizes when all buttons still fit', () => {
    const r = setGrid(deck(), 'main', 3, 3) as DeckConfig
    expect(r.pages[0].rows).toBe(3)
  })
  it('rejects shrinking below a placed button, and bad sizes', () => {
    expect(setGrid(deck(), 'f1', 1, 1)).toHaveProperty('message')
    expect(setGrid(deck(), 'main', 0, 2)).toHaveProperty('message')
    expect(setGrid(deck(), 'main', 2, 9)).toHaveProperty('message')
  })
})

describe('chordFromKeyEvent', () => {
  const ev = (
    key: string,
    code: string,
    m: Partial<Record<'ctrlKey' | 'altKey' | 'shiftKey' | 'metaKey', boolean>> = {},
  ) => ({
    key,
    code,
    ctrlKey: false,
    altKey: false,
    shiftKey: false,
    metaKey: false,
    ...m,
  })

  it('builds ctrl+shift+m', () => {
    expect(chordFromKeyEvent(ev('M', 'KeyM', { ctrlKey: true, shiftKey: true }))).toBe(
      'ctrl+shift+m',
    )
  })
  it('builds meta+=', () => {
    expect(chordFromKeyEvent(ev('=', 'Equal', { metaKey: true }))).toBe('meta+=')
  })
  it('uses the physical key for shifted punctuation', () => {
    expect(chordFromKeyEvent(ev('+', 'Equal', { ctrlKey: true, shiftKey: true }))).toBe(
      'ctrl+shift+=',
    )
    expect(chordFromKeyEvent(ev('$', 'Digit4', { metaKey: true, shiftKey: true }))).toBe(
      'shift+meta+4',
    )
  })
  it('accepts a lone function key', () => {
    expect(chordFromKeyEvent(ev('F13', 'F13'))).toBe('f13')
  })
  it('orders modifiers ctrl, alt, shift, meta', () => {
    expect(
      chordFromKeyEvent(
        ev('a', 'KeyA', { metaKey: true, shiftKey: true, altKey: true, ctrlKey: true }),
      ),
    ).toBe('ctrl+alt+shift+meta+a')
  })
  it('maps named keys', () => {
    expect(chordFromKeyEvent(ev(' ', 'Space', { ctrlKey: true }))).toBe('ctrl+space')
    expect(chordFromKeyEvent(ev('ArrowUp', 'ArrowUp', { altKey: true }))).toBe('alt+up')
    expect(chordFromKeyEvent(ev('PageDown', 'PageDown'))).toBe('pagedown')
    expect(chordFromKeyEvent(ev('Escape', 'Escape'))).toBe('esc')
    expect(chordFromKeyEvent(ev('Enter', 'Enter', { ctrlKey: true }))).toBe('ctrl+enter')
  })
  it('returns null while only a modifier is down or for unknown keys', () => {
    expect(chordFromKeyEvent(ev('Control', 'ControlLeft', { ctrlKey: true }))).toBeNull()
    expect(chordFromKeyEvent(ev('Shift', 'ShiftLeft', { shiftKey: true }))).toBeNull()
    expect(chordFromKeyEvent(ev('Dead', 'KeyE'))).toBe('e')
    expect(chordFromKeyEvent(ev('Unidentified', ''))).toBeNull()
  })
})

describe('filterPresets', () => {
  const p = (id: string, name: string, group: 'office' | 'stream'): Preset => ({
    id,
    name,
    group,
    face: { kind: 'builtin', name: id },
    action: { type: 'text', text: '' },
    bg: '#000000',
  })
  const all = [
    p('copy', 'Copy', 'office'),
    p('rec', 'Record start/stop', 'stream'),
    p('cam', 'Camera (Zoom)', 'office'),
  ]
  it('filters by group', () => {
    expect(filterPresets(all, 'office', '').map((x) => x.id)).toEqual(['copy', 'cam'])
  })
  it('matches name or id case-insensitively, trimmed', () => {
    expect(filterPresets(all, 'office', '  ZOOM ').map((x) => x.id)).toEqual(['cam'])
    expect(filterPresets(all, 'stream', 'rec').map((x) => x.id)).toEqual(['rec'])
    expect(filterPresets(all, 'stream', 'zzz')).toEqual([])
  })
})

describe('History', () => {
  const d = (n: number): DeckConfig => ({ ...deck(), home: `h${n}` })

  it('undoes and redoes', () => {
    const h = new History()
    h.push(d(0))
    h.push(d(1))
    h.push(d(2))
    expect(h.undo()?.home).toBe('h1')
    expect(h.undo()?.home).toBe('h0')
    expect(h.undo()).toBeNull()
    expect(h.redo()?.home).toBe('h1')
    expect(h.redo()?.home).toBe('h2')
    expect(h.redo()).toBeNull()
  })

  it('drops the redo branch on a new push', () => {
    const h = new History()
    h.push(d(0))
    h.push(d(1))
    h.undo()
    h.push(d(5))
    expect(h.canRedo).toBe(false)
    expect(h.undo()?.home).toBe('h0')
  })

  it('caps at 100 entries', () => {
    const h = new History()
    for (let i = 0; i < 150; i++) h.push(d(i))
    let n = 0
    let last: DeckConfig | null = null
    for (let r = h.undo(); r; r = h.undo()) {
      n++
      last = r
    }
    expect(n).toBe(99)
    expect(last?.home).toBe('h50')
  })

  it('coalesces pushes with the same key', () => {
    const h = new History()
    h.push(d(0))
    h.push(d(1), 'label')
    h.push(d(2), 'label')
    expect(h.undo()?.home).toBe('h0')
  })

  it('reports canUndo/canRedo and clears on reset', () => {
    const h = new History()
    h.push(d(0))
    expect(h.canUndo).toBe(false)
    h.push(d(1))
    expect(h.canUndo).toBe(true)
    h.reset(d(9))
    expect(h.canUndo).toBe(false)
    expect(h.canRedo).toBe(false)
  })
})

describe('canonical', () => {
  it('ignores key order and null/undefined fields', () => {
    const a = { x: 1, y: { b: 2, a: null }, z: [1, { q: undefined, p: 3 }] }
    const b = { z: [1, { p: 3 }], y: { b: 2 }, x: 1 }
    expect(canonical(a)).toBe(canonical(b))
  })
})

describe('defaultAction', () => {
  it('builds valid empty-ish actions per type', async () => {
    const { defaultAction } = await import('./deck')
    const d = deck()
    expect(defaultAction('page', d)).toEqual({ type: 'page', op: 'goto', target: 'main' })
    expect(defaultAction('sound', d)).toEqual({ type: 'sound', hash: '', volume: 100 })
    expect(defaultAction('media', d)).toEqual({ type: 'media', key: 'playPause' })
  })
})

describe('classifyRemote', () => {
  it('ignores our own save arriving before save_deck returns (dirty, pending)', () => {
    // baseline = old deck, local edits dirty, event carries what we are saving
    expect(classifyRemote('new', 'old', 'new', true)).toBe('ignore')
  })
  it('ignores an event equal to the baseline', () => {
    expect(classifyRemote('old', 'old', null, false)).toBe('ignore')
  })
  it('flags a foreign change while dirty, reloads when clean', () => {
    expect(classifyRemote('other', 'old', 'new', true)).toBe('conflict')
    expect(classifyRemote('other', 'old', null, false)).toBe('reload')
  })
})

describe('classifyRemote after the save returned', () => {
  it('ignores our own event that resolves after pendingSave was cleared but before baseline caught up', () => {
    expect(classifyRemote('new', 'old', null, true, 'new')).toBe('ignore')
  })
  it('still flags a different external write after our save', () => {
    expect(classifyRemote('ext', 'new', null, true, 'new')).toBe('conflict')
  })
})

describe('updateButtonById', () => {
  it('patches by id even if the slot changed, with an object or a function', () => {
    const moved = moveButton(deck(), 'main', 0, 5)
    const r = updateButtonById(moved, 'main', 'a', (b) => ({ label: `${b.label}!` }))
    expect(r.pages[0].buttons.find((b) => b.id === 'a')).toMatchObject({ slot: 5, label: 'a!' })
    expect(updateButtonById(moved, 'main', 'gone', { label: 'x' })).toBe(moved)
  })
})

describe('obs / system / state validation (parity with Rust)', () => {
  const withBtn = (b: ButtonDef): DeckConfig => {
    const d = deck()
    d.pages[0].buttons = [b]
    return d
  }
  const vol = (over: Partial<ButtonDef> = {}) =>
    btn('v', 0, { action: { type: 'system', op: 'volume' }, mode: 'slider', ...over })

  it('slider <=> system.volume', () => {
    expect(msgs(withBtn(vol()))).toEqual([])
    expect(msgs(withBtn(vol({ mode: 'tap' })))).toEqual([
      'button `v`: the system volume action requires slider mode',
    ])
    expect(msgs(withBtn(btn('m', 0, { mode: 'slider' })))).toEqual([
      'button `m`: slider mode requires the system volume action',
    ])
    expect(msgs(withBtn(btn('m', 0, { action: { type: 'system', op: 'mute' } })))).toEqual([])
  })

  it('obs missing field per op', () => {
    const o = (action: ButtonDef['action']) => msgs(withBtn(btn('o', 0, { action })))
    expect(o({ type: 'obs', op: 'toggleRecord' })).toEqual([])
    expect(o({ type: 'obs', op: 'toggleStream' })).toEqual([])
    expect(o({ type: 'obs', op: 'setScene' })).toEqual(['button `o`: OBS action needs `scene`'])
    expect(o({ type: 'obs', op: 'setScene', scene: '' })).toEqual([
      'button `o`: OBS action needs `scene`',
    ])
    expect(o({ type: 'obs', op: 'toggleMute' })).toEqual(['button `o`: OBS action needs `source`'])
    expect(o({ type: 'obs', op: 'toggleSource', source: 'Cam' })).toEqual([
      'button `o`: OBS action needs `scene`',
    ])
    expect(o({ type: 'obs', op: 'toggleSource', scene: 'S', source: 'Cam' })).toEqual([])
  })

  it('obs-scene template blocks save until scene chosen', () => {
    const tpl = buttonFromPreset({
      id: 'obs-scene',
      name: 'Scene',
      group: 'stream',
      face: { kind: 'none' },
      action: { type: 'obs', op: 'setScene', scene: '' },
      bg: '#3B1F4F',
      mode: 'tap',
    })
    expect(msgs(withBtn({ ...tpl, slot: 0 }))).toEqual([
      'button `obs-scene`: OBS action needs `scene`',
    ])
    expect(firstMissingObsField(tpl.action)).toBe('scene')
    const done = {
      ...tpl,
      slot: 0,
      action: { type: 'obs', op: 'setScene', scene: 'Game' },
    } as ButtonDef
    expect(msgs(withBtn(done))).toEqual([])
    expect(firstMissingObsField(done.action)).toBeNull()
  })

  it('maps op to required fields', () => {
    expect(obsRequiredFields('setScene')).toEqual({ scene: true, source: false })
    expect(obsRequiredFields('toggleRecord')).toEqual({ scene: false, source: false })
    expect(obsRequiredFields('toggleStream')).toEqual({ scene: false, source: false })
    expect(obsRequiredFields('toggleMute')).toEqual({ scene: false, source: true })
    expect(obsRequiredFields('toggleSource')).toEqual({ scene: true, source: true })
  })

  it('state source forms (name may contain colons)', () => {
    const s = (source: string) =>
      msgs(withBtn(btn('s', 0, { state: { source } }))).filter((m) => m.includes('state source'))
    for (const ok of [
      'obs.recording',
      'obs.streaming',
      'obs.sourceMuted:Mic/Aux',
      'obs.scene:Game: Part 2',
      'obs.scene:  Ünï cödé ',
    ])
      expect(s(ok)).toEqual([])
    for (const bad of ['', 'obs.recording:x', 'obs.scene', 'obs.scene:', 'obs.foo:x', 'recording'])
      expect(s(bad)).toEqual([`button \`s\`: state source \`${bad}\` is not valid`])
    expect(parseStateSource('obs.scene:A:B')).toEqual({ kind: 'scene', name: 'A:B' })
    expect(parseStateSource('obs.sourceMuted:x')).toEqual({ kind: 'sourceMuted', name: 'x' })
    expect(parseStateSource('obs.recording')).toEqual({ kind: 'recording' })
    expect(parseStateSource('nope')).toBeNull()
  })

  it('a slider cannot have a state source, but may have look overrides', () => {
    expect(msgs(withBtn(vol({ state: { source: 'obs.recording' } })))).toEqual([
      'button `v`: a slider button cannot have a state source',
    ])
    expect(msgs(withBtn(vol({ state: { onBg: '#112233', onLabel: 'x' } })))).toEqual([])
  })

  it('a system button cannot have a state source', () => {
    for (const op of ['mute', 'micMute'] as const) {
      const b = btn('m', 0, { action: { type: 'system', op }, state: { source: 'obs.recording' } })
      expect(msgs(withBtn(b))).toEqual([
        'button `m`: a system button has its own state and cannot have a state source',
      ])
    }
  })

  it('onBg hex', () => {
    const c = (onBg: string) => msgs(withBtn(btn('k', 0, { state: { onBg } })))
    expect(c('#B91C1C')).toEqual([])
    expect(c('#b91c1c')).toEqual([])
    for (const bad of ['red', '#FFF', '#GGGGGG', 'B91C1C0', '#B91C1C1'])
      expect(c(bad)).toEqual([`button \`k\`: state color \`${bad}\` must look like #RRGGBB`])
  })

  it('onFace glyph is validated like a face', () => {
    expect(msgs(withBtn(btn('g', 0, { state: { onFace: { kind: 'glyph', text: '' } } })))).toEqual([
      'button `g`: the icon text is not allowed: it must be 1 to 4 characters',
    ])
  })

  it('modeForAction locks slider to volume', () => {
    expect(modeForAction({ type: 'system', op: 'volume' }, 'tap')).toBe('slider')
    expect(modeForAction({ type: 'system', op: 'mute' }, 'slider')).toBe('tap')
    expect(modeForAction({ type: 'text', text: '' }, 'slider')).toBe('tap')
    expect(modeForAction({ type: 'text', text: '' }, 'hold')).toBe('tap')
    expect(modeForAction({ type: 'hotkey', chord: 'a' }, 'hold')).toBe('hold')
  })

  it('defaults for new action types and presets carry mode/state', () => {
    expect(defaultAction('obs', deck())).toEqual({ type: 'obs', op: 'toggleRecord' })
    expect(defaultAction('system', deck())).toEqual({ type: 'system', op: 'mute' })
    const b = buttonFromPreset({
      id: 'system-volume',
      name: 'Volume',
      group: 'stream',
      face: { kind: 'none' },
      action: { type: 'system', op: 'volume' },
      bg: '#3B1F4F',
      mode: 'slider',
      state: { onBg: '#B91C1C' },
    })
    expect(b.mode).toBe('slider')
    expect(b.state).toEqual({ onBg: '#B91C1C' })
  })
})

describe('state editor helpers', () => {
  it('stateSourceKind / buildStateSource round-trip, names keep colons', () => {
    expect(stateSourceKind(null)).toEqual({ kind: 'auto', name: '' })
    expect(stateSourceKind(undefined)).toEqual({ kind: 'auto', name: '' })
    expect(stateSourceKind('obs.recording')).toEqual({ kind: 'recording', name: '' })
    expect(stateSourceKind('obs.streaming')).toEqual({ kind: 'streaming', name: '' })
    expect(stateSourceKind('obs.scene:A:B')).toEqual({ kind: 'scene', name: 'A:B' })
    expect(stateSourceKind('obs.sourceMuted:')).toEqual({ kind: 'sourceMuted', name: '' })
    expect(stateSourceKind('weird')).toEqual({ kind: 'other', name: 'weird' })
    expect(buildStateSource('auto', '')).toBeNull()
    expect(buildStateSource('recording', 'ignored')).toBe('obs.recording')
    expect(buildStateSource('scene', 'A:B')).toBe('obs.scene:A:B')
    expect(buildStateSource('sourceMuted', '')).toBe('obs.sourceMuted:')
  })

  it('normalizeState drops empties and returns null when nothing is left', () => {
    expect(normalizeState({})).toBeNull()
    expect(normalizeState({ source: null, onFace: null, onBg: null, onLabel: '' })).toBeNull()
    expect(normalizeState({ onFace: { kind: 'none' } })).toEqual({ onFace: { kind: 'none' } })
    expect(normalizeState({ source: 'obs.recording', onLabel: 'REC' })).toEqual({
      source: 'obs.recording',
      onLabel: 'REC',
    })
    expect(normalizeState({ onBg: '#B91C1C' })).toEqual({ onBg: '#B91C1C' })
  })
})

describe('changeAction / mergeState', () => {
  it('switching to volume locks slider and drops state.source, keeping the look', () => {
    const b = btn('r', 0, {
      action: { type: 'obs', op: 'toggleRecord' },
      state: { source: 'obs.recording', onBg: '#B91C1C' },
    })
    const r = changeAction(b, { type: 'system', op: 'volume' })
    expect(r.mode).toBe('slider')
    expect(r.state).toEqual({ onBg: '#B91C1C' })
    const d = deck()
    d.pages[0].buttons = [{ ...b, ...r } as ButtonDef]
    expect(msgs(d)).toEqual([])
  })
  it('leaving volume goes back to tap; plain changes keep state', () => {
    const v = btn('v', 0, { action: { type: 'system', op: 'volume' }, mode: 'slider' })
    expect(changeAction(v, { type: 'system', op: 'mute' }).mode).toBe('tap')
    const s = btn('s', 0, { state: { source: 'obs.streaming' } })
    expect(changeAction(s, { type: 'text', text: 'x' }).state).toBeUndefined()
  })
  it('mergeState merges onto the current state', () => {
    expect(mergeState({ onBg: '#112233' }, { onLabel: 'x' })).toEqual({
      onBg: '#112233',
      onLabel: 'x',
    })
    expect(mergeState(null, { onBg: null })).toBeNull()
  })
})

describe('commandHash (vectors printed by Rust command_hash)', () => {
  it('ASCII with cwd', async () => {
    expect(await commandHash('git', ['commit', '-am', 'WIP'], '/repo')).toBe(
      '7adae635f07faff40c57042ed5d0246b3c3707e79f235e2fd6721610f1917dee',
    )
  })
  it('no args, no cwd (null)', async () => {
    expect(await commandHash('echo', [])).toBe(
      '6f12e19486bed55045482e0baacd40982ad6fab8928a4bba4af8bec4a12e42b5',
    )
    expect(await commandHash('echo', [], null)).toBe(await commandHash('echo', []))
  })
  it('Unicode, quotes, backslashes and control characters', async () => {
    expect(
      await commandHash(
        'päth/ü',
        ['héllo wörld "q" & | 日本語 😀', 'a\\b', 'tab\there\nnl\u0001'],
        'C:\\Users\\Đạt\\repo',
      ),
    ).toBe('1b9ea34c3c611fe519c64491afba9aee7b74bfbc41542568b8af7daca4f8ba87')
  })
})

describe('actions pack validation', () => {
  const btn = (action: ActionDef, mode: ButtonDef['mode'] = 'tap'): ButtonDef => ({
    id: 'x',
    slot: 0,
    label: 'X',
    face: { kind: 'none' },
    bg: '#000000',
    fg: '#ffffff',
    mode,
    action,
    state: null,
  })
  const msgs = (b: ButtonDef) =>
    validateDeck({
      version: 1,
      home: 'h',
      pages: [{ id: 'h', name: 'H', parent: null, rows: 2, cols: 3, buttons: [b] }],
    }).map((i) => i.message)

  it('power requires confirm and confirm requires power', () => {
    expect(msgs(btn({ type: 'power', op: 'sleep' }, 'confirm'))).toEqual([])
    expect(msgs(btn({ type: 'power', op: 'sleep' }))).toEqual([
      'button `x`: a power action requires confirm mode',
    ])
    expect(msgs(btn({ type: 'text', text: 'a' }, 'confirm'))).toEqual([
      'button `x`: confirm mode requires a power action',
    ])
  })
  it('modeForAction locks power to confirm and releases it again', () => {
    expect(modeForAction({ type: 'power', op: 'restart' }, 'tap')).toBe('confirm')
    expect(modeForAction({ type: 'text', text: '' }, 'confirm')).toBe('tap')
    expect(modeForAction({ type: 'power', op: 'restart' }, 'confirm')).toBe('confirm')
  })
  it('timer minutes must be 1 to 180', () => {
    expect(msgs(btn({ type: 'timer', minutes: 1 }))).toEqual([])
    expect(msgs(btn({ type: 'timer', minutes: 180 }))).toEqual([])
    expect(msgs(btn({ type: 'timer', minutes: 0 }))).toEqual([
      'button `x`: timer minutes 0 must be 1 to 180',
    ])
    expect(msgs(btn({ type: 'timer', minutes: 181 }))).toEqual([
      'button `x`: timer minutes 181 must be 1 to 180',
    ])
  })
  it('command needs a program and a non-empty cwd when set', () => {
    expect(msgs(btn({ type: 'command', program: 'git', args: [] }))).toEqual([])
    expect(msgs(btn({ type: 'command', program: ' ', args: [] }))).toEqual([
      'button `x`: command program is empty',
    ])
    expect(msgs(btn({ type: 'command', program: 'git', args: [], cwd: '' }))).toEqual([
      'button `x`: choose a folder first',
    ])
  })
  it('empty hotkey template says to record a shortcut', () => {
    expect(msgs(btn({ type: 'hotkey', chord: '' }))).toEqual([
      'button `x`: record a shortcut first',
    ])
  })
  it('templates point at the field to fill', () => {
    expect(firstMissingTemplateField({ type: 'hotkey', chord: '' })).toBe('hotkey')
    expect(firstMissingTemplateField({ type: 'command', program: 'git', args: [], cwd: '' })).toBe(
      'cwd',
    )
    expect(firstMissingTemplateField({ type: 'command', program: 'git', args: [] })).toBeNull()
  })
})

describe('meeting filter', () => {
  const m = (id: string, app?: Preset['app'], group: Preset['group'] = 'meeting'): Preset => ({
    id,
    name: id,
    group,
    app,
    face: { kind: 'none' },
    action: { type: 'hotkey', chord: 'ctrl+m' },
    bg: '#000000',
  })
  const all = [
    m('t1', 'teams'),
    m('z1', 'zoom'),
    m('g1'),
    m('z2', 'zalo'),
    m('sys', null, 'system'),
  ]
  it('filters by app, generic and all', () => {
    const ids = (a: Parameters<typeof filterPresets>[3]) =>
      filterPresets(all, 'meeting', '', a).map((x) => x.id)
    expect(ids('all')).toEqual(['t1', 'z1', 'g1', 'z2'])
    expect(ids('zoom')).toEqual(['z1'])
    expect(ids('generic')).toEqual(['g1'])
    expect(ids('zalo')).toEqual(['z2'])
  })
  it('ignores the app filter outside the meeting group', () => {
    expect(filterPresets(all, 'system', '', 'zoom').map((x) => x.id)).toEqual(['sys'])
  })
})

describe('named keys', () => {
  it('knows grave, which the VS Code terminal preset uses', () => {
    const button = btn('t', 0, { action: { type: 'hotkey', chord: 'ctrl+grave' } })
    const page = { id: 'main', name: 'Main', parent: null, rows: 1, cols: 1, buttons: [button] }
    expect(validateDeck({ version: 1, home: 'main', pages: [page] })).toEqual([])
  })
})

describe('button page of a grid', () => {
  const page = (id: string, name: string) => ({
    id,
    name,
    parent: null,
    rows: 1,
    cols: 1,
    buttons: [],
  })
  const deck: DeckConfig = {
    version: 1,
    home: 'main',
    pages: [page('main', 'Main'), page('dev', 'Dev')],
  }

  it('is the chosen page, or home when none is chosen or it is gone', () => {
    expect(deckPageOf(deck, 'dev')?.id).toBe('dev')
    expect(deckPageOf(deck, '')?.id).toBe('main')
    expect(deckPageOf(deck, 'gone')?.id).toBe('main')
  })

  it('offers home first and keeps a missing choice visible', () => {
    const all = [
      { value: '', label: 'Home page (Main)' },
      { value: 'dev', label: 'Dev' },
    ]
    expect(deckPageChoices(deck, '')).toEqual(all)
    expect(deckPageChoices(deck, 'dev')).toEqual(all)
    expect(deckPageChoices(deck, 'gone')).toEqual([
      ...all,
      { value: 'gone', label: 'gone (missing)' },
    ])
    // The home page may also have been chosen by its id.
    expect(deckPageChoices(deck, 'main')[0]).toEqual({ value: 'main', label: 'Home page (Main)' })
    expect(deckPageChoices(null, 'dev').map((c) => c.value)).toEqual(['', 'dev'])
  })
})
