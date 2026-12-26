import { describe, expect, it } from 'vitest'
import type { ButtonDef, DeckConfig, PageConfig } from './deck'
import { validateDeck } from './deck'
import type { PageTemplate, PanelConfig, PanelPage, WidgetSpec } from './panel'
import {
  EMPTY_BUTTON,
  addGrid,
  addPageForSet,
  addPageFrom,
  addSet,
  chooseSet,
  deleteRefusal,
  deleteSet,
  duplicateSet,
  editPage,
  firstEmptySlot,
  homeFollowers,
  openSet,
  orphanedSet,
  pagesShowing,
  parentChoices,
  placeNew,
  remove,
  replaceWith,
  resolveView,
  setChoices,
  setTree,
  type Screen,
} from './screen'

const button = (id: string, slot: number, target?: string, op: 'goto' | 'open' = 'open') =>
  ({
    ...{ id, slot, label: id, face: { kind: 'none' }, bg: '#000000', fg: '#ffffff' },
    ...{ mode: 'tap', state: null },
    action: target ? { type: 'page', op, target } : { type: 'media', key: 'mute' },
  }) as ButtonDef
const set = (id: string, name: string, parent: string | null, buttons: ButtonDef[] = []) =>
  ({ id, name, parent, rows: 2, cols: 4, buttons }) as PageConfig

/** main > stream > deep; office; extra (only "go to" leads there); loose (nothing does). */
const deck: DeckConfig = {
  version: 1,
  home: 'main',
  pages: [
    set('main', 'Main', null, [button('a', 0, 'stream'), button('b', 1, 'extra', 'goto')]),
    set('stream', 'Stream', 'main', [button('c', 1, 'deep')]),
    set('deep', 'Deep', 'stream'),
    set('office', 'Office', null, [button('d', 0)]),
    set('extra', 'Extra', null),
    set('loose', 'Loose', null, [button('e', 0, 'in-loose')]),
    set('in-loose', 'In loose', 'loose', [button('f', 1)]),
  ],
}
const page = (id: string, name: string, shows?: string): PanelPage => ({
  ...{ id, name, icon: 'grid', enabled: true },
  widgets:
    shows === undefined
      ? []
      : [{ id: `${id}-deck`, type: 'deck', x: 0, y: 0, w: 12, h: 6, options: { page: shows } }],
})
const panel: PanelConfig = {
  version: 1,
  pages: [
    page('home', 'Home'),
    page('follow', 'Follow', ''),
    page('gone', 'Gone', 'not-there'),
    page('work', 'Office', 'office'),
    page('work2', 'Second', 'office'),
    page('sub', 'Sub', 'stream'),
  ],
}
const screen: Screen = { panel, deck }
const gridSpec: WidgetSpec = {
  ...{ type: 'deck', name: 'Button grid', group: 'Buttons', description: '' },
  ...{ w: 12, h: 6, minW: 2, minH: 2, plugin: null },
}
const deckTemplate = (id: string, name: string, shows: string): PageTemplate => ({
  ...page(id, name, shows),
})
const names = (pages: PanelPage[]) => pages.map((p) => p.id)

describe('where sets are used', () => {
  it('counts a grid that names no set, or one that is gone, as following the home set', () => {
    expect(names(pagesShowing(screen, 'main'))).toEqual(['follow', 'gone'])
    expect(names(homeFollowers(screen))).toEqual(['follow', 'gone'])
    expect(names(pagesShowing(screen, 'office'))).toEqual(['work', 'work2'])
    const named = chooseSet(screen, 'follow', 'main')
    expect(names(pagesShowing(named, 'main'))).toEqual(['follow', 'gone'])
    expect(names(homeFollowers(named))).toEqual(['gone'])
  })

  it('lists the sets as a tree', () => {
    expect(setTree(deck).map(({ set: s, depth }) => `${depth}${s.id}`)).toEqual([
      ...['0main', '1stream', '2deep', '0office', '0extra', '0loose', '1in-loose'],
    ])
    const choices = setChoices(deck, 'not-there')
    expect(choices[0]).toEqual({ value: '', label: 'Home set (Main)' })
    expect(choices[1]).toEqual({ value: 'main', label: 'Main' })
    expect(choices[2].label.trim()).toBe('Stream')
    expect(choices.at(-1)).toEqual({ value: 'not-there', label: 'not-there (missing)' })
  })

  it('offers no folder inside a set as its place', () => {
    const places = parentChoices(deck, 'main').map((c) => c.value)
    expect(places).toEqual(['', 'office', 'extra', 'loose', 'in-loose'])
  })
})

describe('what is open', () => {
  const crumbs = (s: Screen, view: { page: string | null; set: string | null }) =>
    resolveView(s, view).crumbs.map((c) => c.id)

  it('shows the way from the set of the grid, even when that is a folder', () => {
    expect(crumbs(screen, { page: 'follow', set: null })).toEqual(['main'])
    expect(crumbs(screen, { page: 'follow', set: 'deep' })).toEqual(['main', 'stream', 'deep'])
    expect(crumbs(screen, { page: 'sub', set: 'deep' })).toEqual(['stream', 'deep'])
    expect(crumbs(screen, { page: null, set: 'in-loose' })).toEqual(['loose', 'in-loose'])
  })

  it('falls back to what is there', () => {
    expect(crumbs(screen, { page: 'sub', set: 'office' })).toEqual(['stream'])
    expect(resolveView(screen, { page: 'nope', set: null }).page?.id).toBe('home')
    expect(resolveView(screen, { page: null, set: 'nope' }).page?.id).toBe('home')
    expect(resolveView(screen, { page: 'home', set: 'main' })).toMatchObject({
      grid: null,
      set: null,
    })
  })

  it('opens a set where phones show it', () => {
    expect(openSet(screen, 'deep', 'follow')).toEqual({ page: 'follow', set: 'deep' })
    expect(openSet(screen, 'deep', 'sub')).toEqual({ page: 'sub', set: 'deep' })
    expect(openSet(screen, 'stream', 'home')).toEqual({ page: 'sub', set: 'stream' })
    expect(openSet(screen, 'deep', 'home')).toEqual({ page: 'follow', set: 'deep' })
    expect(openSet(screen, 'extra', 'follow')).toEqual({ page: null, set: 'extra' })
  })
})

describe('sets', () => {
  it('cannot be deleted while something uses them', () => {
    expect(deleteRefusal(screen, 'main')).toBe('It is the home set.')
    expect(deleteRefusal(screen, 'office')).toBe('It is on “Office”, “Second”.')
    expect(deleteRefusal(screen, 'extra')).toBe('A button in “Main” opens it.')
    expect(deleteRefusal(screen, 'stream')).toContain('“Sub”')
    expect(deleteRefusal(screen, 'loose')).toBeNull()
    expect(deleteSet(screen, 'office')).toBe(screen)
  })

  it('cannot be deleted while a folder in them is used', () => {
    const used = chooseSet(screen, 'sub', 'in-loose')
    expect(deleteRefusal(used, 'loose')).toBe('It is on “Sub”.')
  })

  it('go with the folders in them', () => {
    const left = deleteSet(screen, 'loose').deck
    expect(left.pages.map((s) => s.id)).toEqual(['main', 'stream', 'deep', 'office', 'extra'])
    expect(validateDeck(left)).toEqual([])
  })

  it('are copied with their folders, and lead to the copies', () => {
    const { deck: next, id } = duplicateSet(deck, 'loose')
    expect(id).toBe('loose-2')
    const copy = next.pages.find((s) => s.id === id)!
    expect(copy).toMatchObject({ name: 'Loose copy', parent: null })
    expect(copy.buttons[0].action).toMatchObject({ target: 'in-loose-2' })
    expect(next.pages.find((s) => s.id === 'in-loose-2')).toMatchObject({ parent: 'loose-2' })
    expect(validateDeck(next)).toEqual([])
    const inner = duplicateSet(deck, 'stream').deck.pages.find((s) => s.id === 'stream-2')
    expect(inner).toMatchObject({ parent: 'main' })
  })

  it('get an id of their own', () => {
    expect(addSet(deck, 'Office').id).toBe('office-2')
    expect(addSet(deck, 'Họp').deck.pages.at(-1)).toMatchObject({ name: 'Họp', rows: 2, cols: 4 })
  })
})

describe('pages with a button grid', () => {
  it('start with an empty set named after the page', () => {
    const next = addGrid(screen, 'home', gridSpec)!
    expect(next.deck.pages.at(-1)).toMatchObject({ name: 'Home', parent: null, buttons: [] })
    expect(pagesShowing(next, next.deck.pages.at(-1)!.id).map((p) => p.id)).toEqual(['home'])
    expect(addGrid(screen, 'work', gridSpec)).toBeNull()
    expect(screen.deck.pages).toHaveLength(7)
  })

  it('made from the template "Deck" do not follow the home set', () => {
    const { screen: next, id } = addPageFrom(screen, deckTemplate('deck', 'Deck', ''), [])
    expect(resolveView(next, { page: id, set: null }).set).toMatchObject({
      name: 'Deck',
      buttons: [],
    })
    expect(names(homeFollowers(next))).toEqual(['follow', 'gone'])
  })

  it('use the set of their template, or get it back', () => {
    const templates = [
      set('office', 'Office', null, [button('d', 0)]),
      set('dev', 'Dev', null, [button('a', 0)]),
    ]
    const office = addPageFrom(screen, deckTemplate('office', 'Office', 'office'), templates)
    expect(office.screen.deck).toBe(deck)
    const dev = replaceWith(screen, 'home', deckTemplate('dev', 'Dev', 'dev'), templates)
    expect(dev.deck.pages.at(-1)).toMatchObject({ id: 'dev', buttons: [{ id: 'a-2' }] })
    expect(validateDeck(dev.deck)).toEqual([])
  })

  it('share a name with their set only while nothing else shows it', () => {
    expect(editPage(screen, 'work', { name: 'Desk' }).deck).toBe(deck)
    const alone = remove(screen, { kind: 'page', page: 'work2' })
    const renamed = editPage(alone, 'work', { name: 'Desk' })
    expect(renamed.deck.pages.find((s) => s.id === 'office')?.name).toBe('Desk')
    expect(editPage(alone, 'follow', { name: 'X' }).deck).toBe(deck)
    expect(editPage(alone, 'work', { icon: 'sun' }).deck).toBe(deck)
  })
})

describe('taking a grid off the phone', () => {
  const { screen: added, id } = addPageFrom(screen, deckTemplate('deck', 'Deck', ''), [])
  const mine = resolveView(added, { page: id, set: null }).set!

  it('keeps its set unless asked', () => {
    const what = { kind: 'page', page: id } as const
    const kept = remove(added, what)
    expect(kept.deck).toBe(added.deck)
    expect(orphanedSet(added, kept, id)).toEqual(mine)
    expect(deleteSet(kept, mine.id).deck.pages).toEqual(deck.pages)
  })

  it('never deletes a set that something else uses', () => {
    const what = { kind: 'widgets', page: 'work' } as const
    expect(orphanedSet(screen, remove(screen, what), 'work')).toBeNull()
    expect(orphanedSet(screen, remove(screen, { kind: 'page', page: 'home' }), 'home')).toBeNull()
  })
})

describe('a page for a set', () => {
  it('has a grid that shows it', () => {
    const { screen: next, id } = addPageForSet(screen, 'loose', gridSpec)
    expect(next.panel.pages.at(-1)).toMatchObject({ id, name: 'Loose' })
    expect(resolveView(next, { page: id, set: null }).set?.id).toBe('loose')
  })
})

describe('a new button', () => {
  it('goes to the first free slot, never to that of Back', () => {
    expect(firstEmptySlot(deck.pages[0])).toBe(2)
    expect(firstEmptySlot(deck.pages[2])).toBe(1)
    expect(firstEmptySlot({ ...deck.pages[3], rows: 1, cols: 1 })).toBeNull()
  })

  it('is refused when the deck changed while its file was picked', () => {
    const place = (id: string, slot: number, wasFree = true) =>
      placeNew(deck, id, slot, EMPTY_BUTTON, wasFree)
    expect(place('nope', 0)).toContain('was deleted')
    expect(place('main', 8)).toContain('no longer exists')
    expect(place('main', 0)).toContain('now taken')
    expect(place('stream', 0)).toContain('Back')
    expect(place('main', 0, false)).toMatchObject({ version: 1 })
    expect(place('main', 2)).toMatchObject({ version: 1 })
  })
})

describe('a grid on a page with widgets', () => {
  const page = { ...screen.panel.pages[0], id: 'busy', widgets: [] }
  const clock = { id: 'c', type: 'clock' as const, x: 0, y: 0, w: 6, h: 3, options: {} }
  const on = (widgets: (typeof clock)[]) =>
    addGrid(
      { ...screen, panel: { ...screen.panel, pages: [{ ...page, widgets }] } },
      'busy',
      gridSpec,
    )?.panel.pages[0].widgets.at(-1)

  it('takes the largest free place', () => {
    expect(on([clock])).toMatchObject({ type: 'deck', x: 0, y: 3, w: 12, h: 3 })
  })
  it('is refused only when nothing is free', () => {
    expect(on([{ ...clock, w: 12, h: 6 }])).toBeUndefined()
  })
})

describe('the home set', () => {
  it('chosen again is no change', () => {
    const before = screen.panel.pages.find((p) => p.widgets.some((w) => !w.options.page))!
    const other = chooseSet(screen, before.id, 'loose')
    const back = chooseSet(other, before.id, '')
    expect(back.panel.pages.find((p) => p.id === before.id)?.widgets[0].options).toEqual({})
  })
})
