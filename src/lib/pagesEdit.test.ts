import { describe, expect, it } from 'vitest'
import {
  addRefusal,
  blankPage,
  catalogGroups,
  cityOf,
  duplicatePage,
  enabledPosition,
  isLastShown,
  keyEdit,
  movePage,
  replaceWidgets,
  slugId,
  setOptions,
  zoneWithTz,
} from './pagesEdit'
import {
  allIds,
  type PageTemplate,
  type PanelConfig,
  type PanelPage,
  type Widget,
  type WidgetSpec,
  type WidgetType,
} from './panel'

const widget = (id: string, type: WidgetType = 'note', options = {}): Widget => ({
  id,
  type,
  x: 0,
  y: 0,
  w: 2,
  h: 1,
  options,
})
const page = (id: string, widgets: Widget[] = [], enabled = true): PanelPage => ({
  id,
  name: id,
  icon: 'home',
  enabled,
  widgets,
})
const panel = (...pages: PanelPage[]): PanelConfig => ({ version: 1, pages })
const ids = (p: PanelConfig) => p.pages.map((x) => x.id)

describe('slugId', () => {
  it('keeps a-z and 0-9 and joins the rest with a dash', () => {
    expect(slugId('My Page  #2')).toBe('my-page-2')
    expect(slugId('  Home! ')).toBe('home')
  })
  it('falls back to page', () => {
    expect(slugId('')).toBe('page')
    expect(slugId('日本')).toBe('page')
  })
  it('leaves room for a suffix within the 32 characters of an id', () => {
    const slug = slugId(`${'a'.repeat(27)} ${'b'.repeat(12)}`)
    expect(slug).toBe('a'.repeat(27))
  })
})

describe('pages', () => {
  it('makes a blank page with a free id', () => {
    expect(blankPage(new Set(['new-page']))).toEqual({
      id: 'new-page-2',
      name: 'New page',
      icon: 'grid',
      enabled: true,
      widgets: [],
    })
  })

  it('moves a page to an index', () => {
    const p = panel(page('a'), page('b'), page('c'))
    expect(ids(movePage(p, 0, 2))).toEqual(['b', 'c', 'a'])
    expect(ids(movePage(p, 2, 0))).toEqual(['c', 'a', 'b'])
    expect(ids(p)).toEqual(['a', 'b', 'c'])
  })
  it('refuses a move out of the list', () => {
    const p = panel(page('a'), page('b'))
    expect(movePage(p, 0, -1)).toBe(p)
    expect(movePage(p, 1, 2)).toBe(p)
    expect(movePage(p, 1, 1)).toBe(p)
  })

  it('duplicates a page after itself with new ids and its own options', () => {
    const p = panel(page('a', [widget('w1', 'worldClock', { zones: [] }), widget('w2')]), page('b'))
    const next = duplicatePage(p, 'a')
    expect(next.pages.map((x) => x.name)).toEqual(['a', 'a copy', 'b'])
    expect(allIds(next).size).toBe(7)
    expect(next.pages[1].widgets[0]).toEqual({ ...p.pages[0].widgets[0], id: 'worldclock' })
    expect(next.pages[1].widgets[0].options.zones).not.toBe(p.pages[0].widgets[0].options.zones)
  })
  it('keeps the name of a copy within 40 characters', () => {
    const p = panel({ ...page('a'), name: 'x'.repeat(40) })
    expect(duplicatePage(p, 'a').pages[1].name).toBe(`${'x'.repeat(35)} copy`)
  })

  it('replaces the widgets only, with unused ids', () => {
    const t: PageTemplate = {
      id: 'home',
      name: 'Home',
      icon: 'star',
      widgets: [widget('home-note')],
    }
    const old = { ...page('mine', [widget('home-note')], false), name: 'Mine' }
    const next = replaceWidgets(old, t, allIds(panel(old)))
    expect(next).toEqual({ ...old, widgets: [{ ...t.widgets[0], id: 'home-note-2' }] })
  })

  it('knows the last shown page', () => {
    const p = panel(page('a'), page('b', [], false))
    expect(isLastShown(p, 'a')).toBe(true)
    expect(isLastShown(p, 'b')).toBe(false)
    expect(isLastShown(panel(page('a'), page('b')), 'a')).toBe(false)
  })

  it('counts enabled pages only for the dots', () => {
    const pages = [page('a', [], false), page('b'), page('c')]
    expect(enabledPosition(pages, 'c')).toEqual({ index: 1, count: 2 })
    expect(enabledPosition(pages, 'a')).toEqual({ index: -1, count: 2 })
  })
})

describe('widgets', () => {
  it('says why a widget cannot be added', () => {
    const full = page(
      'a',
      Array.from({ length: 24 }, (_, i) => widget(`w${i}`)),
    )
    expect(addRefusal(full, 'note')).toBe('A page can hold at most 24 widgets')
    expect(addRefusal(page('a', [widget('d', 'deck')]), 'deck')).toBe(
      'This page already has a button grid',
    )
    expect(addRefusal(page('a', [widget('d', 'deck')]), 'note')).toBe('No room on this page')
  })

  it('merges options into one widget', () => {
    const p = page('a', [widget('w1', 'note', { title: 'T' }), widget('w2')])
    const next = setOptions(p, 'w1', { text: 'x' })
    expect(next.widgets[0].options).toEqual({ title: 'T', text: 'x' })
    expect(next.widgets[1]).toBe(p.widgets[1])
  })

  it('groups the catalog in order and filters by name or description', () => {
    const spec = (type: WidgetType, name: string, group: string, description: string) =>
      ({
        type,
        name,
        group,
        description,
        w: 2,
        h: 1,
        minW: 2,
        minH: 1,
        plugin: null,
      }) satisfies WidgetSpec
    const specs = [
      spec('clock', 'Clock', 'Time', 'Large time'),
      spec('note', 'Note', 'Personal', 'Written on the computer'),
      spec('countdown', 'Countdown', 'Time', 'Time left'),
    ]
    const found = (query: string) =>
      catalogGroups(specs, query).map((g) => [g.name, ...g.specs.map((s) => s.type)])
    expect(found('')).toEqual([
      ['Time', 'clock', 'countdown'],
      ['Personal', 'note'],
    ])
    expect(found(' COMPUTER ')).toEqual([['Personal', 'note']])
    expect(found('zzz')).toEqual([])
  })

  it('maps keys to edits', () => {
    expect(keyEdit('ArrowLeft', false)).toEqual({ kind: 'move', dx: -1, dy: 0 })
    expect(keyEdit('ArrowDown', true)).toEqual({ kind: 'resize', dx: 0, dy: 1 })
    expect(keyEdit('Delete', false)).toEqual({ kind: 'remove' })
    expect(keyEdit('a', false)).toBeNull()
  })
})

describe('time zones', () => {
  it('names a zone by its city', () => {
    expect(cityOf('Asia/Ho_Chi_Minh')).toBe('Ho Chi Minh')
    expect(cityOf('America/Argentina/Buenos_Aires')).toBe('Buenos Aires')
    expect(cityOf('UTC')).toBe('UTC')
  })
  it('renames with the zone unless the label was typed', () => {
    expect(zoneWithTz({ label: 'Tokyo', tz: 'Asia/Tokyo' }, 'Europe/Paris')).toEqual({
      label: 'Paris',
      tz: 'Europe/Paris',
    })
    expect(zoneWithTz({ label: 'Office', tz: 'Asia/Tokyo' }, 'Europe/Paris').label).toBe('Office')
  })
})
