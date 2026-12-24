import { describe, expect, it } from 'vitest'
import {
  addWidget,
  allIds,
  cellFromPoint,
  duplicateWidget,
  firstFree,
  inGrid,
  MAX_WIDGETS_PER_PAGE,
  moveWidget,
  overlaps,
  pageFromTemplate,
  placementError,
  removeWidget,
  resizeWidget,
  uniqueId,
  type PageTemplate,
  type PanelPage,
  type Widget,
  type WidgetSpec,
  type WidgetType,
} from './panel'

const spec = (
  type: WidgetType,
  w: number,
  h: number,
  minW: number,
  minH: number,
): WidgetSpec => ({ type, name: type, group: 'g', description: '', w, h, minW, minH })

const SPECS = [
  spec('clock', 6, 3, 3, 2),
  spec('worldClock', 4, 2, 2, 1),
  spec('media', 6, 3, 4, 2),
  spec('deck', 12, 6, 2, 1),
]
const specOf = (type: WidgetType) => SPECS.find((s) => s.type === type)!

const widget = (
  id: string,
  type: WidgetType,
  x: number,
  y: number,
  w: number,
  h: number,
  options: Record<string, unknown> = {},
): Widget => ({ id, type, x, y, w, h, options })

const page = (...widgets: Widget[]): PanelPage => ({
  id: 'p',
  name: 'P',
  icon: 'home',
  enabled: true,
  widgets,
})

/** Freezes the whole tree, so any mutation by the code under test throws. */
function frozen<T>(value: T): T {
  if (value && typeof value === 'object') {
    Object.values(value).forEach(frozen)
    Object.freeze(value)
  }
  return value
}

const two = () =>
  frozen(page(widget('a', 'clock', 0, 0, 6, 3), widget('b', 'clock', 6, 0, 6, 3)))

describe('geometry', () => {
  it('overlaps only when cells are shared, not on touching edges', () => {
    const a = { x: 2, y: 2, w: 3, h: 2 }
    expect(overlaps(a, { x: 4, y: 3, w: 2, h: 2 })).toBe(true)
    expect(overlaps(a, { x: 5, y: 2, w: 2, h: 2 })).toBe(false)
    expect(overlaps(a, { x: 2, y: 4, w: 3, h: 2 })).toBe(false)
  })

  it('inGrid accepts the full grid and refuses anything outside or not a whole cell', () => {
    expect(inGrid({ x: 0, y: 0, w: 12, h: 6 })).toBe(true)
    expect(inGrid({ x: -1, y: 0, w: 2, h: 2 })).toBe(false)
    expect(inGrid({ x: 0, y: -1, w: 2, h: 2 })).toBe(false)
    expect(inGrid({ x: 11, y: 0, w: 2, h: 1 })).toBe(false)
    expect(inGrid({ x: 0, y: 5, w: 1, h: 2 })).toBe(false)
    expect(inGrid({ x: 0, y: 0, w: 0, h: 1 })).toBe(false)
    expect(inGrid({ x: 0.5, y: 0, w: 2, h: 2 })).toBe(false)
  })

  it('placementError names the reason and ignores the widget itself', () => {
    const p = two()
    const clock = specOf('clock')
    expect(placementError(p, 'a', { x: 0, y: 0, w: 6, h: 3 }, clock)).toBeNull()
    expect(placementError(p, 'a', { x: 7, y: 0, w: 6, h: 3 }, clock)).toBe('grid')
    expect(placementError(p, 'a', { x: 0, y: 0, w: 2, h: 3 }, clock)).toBe('min')
    expect(placementError(p, 'a', { x: 0, y: 0, w: 6, h: 1 }, clock)).toBe('min')
    expect(placementError(p, 'a', { x: 3, y: 0, w: 6, h: 3 }, clock)).toBe('overlap')
  })
})

describe('moving and resizing', () => {
  it('moves into free cells, returning a new page', () => {
    const p = two()
    const moved = moveWidget(p, 'b', 3, 3, SPECS)
    expect(moved).not.toBe(p)
    expect(moved.widgets[1]).toEqual(widget('b', 'clock', 3, 3, 6, 3))
    expect(moved.widgets[0]).toBe(p.widgets[0])
  })

  it('move_refuses_overlap', () => {
    const p = two()
    expect(moveWidget(p, 'b', 3, 0, SPECS)).toBe(p)
  })

  it('move_refuses_leaving_the_grid', () => {
    const p = frozen(page(widget('a', 'clock', 0, 0, 6, 3)))
    expect(moveWidget(p, 'a', 7, 0, SPECS)).toBe(p)
    expect(moveWidget(p, 'a', 0, 4, SPECS)).toBe(p)
  })

  it('refuses an unknown widget or a type without a spec', () => {
    const p = two()
    expect(moveWidget(p, 'nope', 0, 3, SPECS)).toBe(p)
    expect(resizeWidget(p, 'nope', 4, 2, SPECS)).toBe(p)
    expect(moveWidget(p, 'a', 0, 3, [])).toBe(p)
  })

  it('resize_refuses_below_min', () => {
    const p = frozen(page(widget('m', 'media', 0, 0, 6, 3)))
    expect(resizeWidget(p, 'm', 3, 2, SPECS)).toBe(p)
    expect(resizeWidget(p, 'm', 4, 1, SPECS)).toBe(p)
    expect(resizeWidget(p, 'm', 4, 2, SPECS).widgets[0]).toEqual(widget('m', 'media', 0, 0, 4, 2))
  })

  it('resize refuses overlapping a neighbour', () => {
    const p = two()
    expect(resizeWidget(p, 'a', 7, 3, SPECS)).toBe(p)
  })
})

describe('adding and removing', () => {
  it('firstFree scans row-major and returns null when full', () => {
    expect(firstFree(page(), 12, 6)).toEqual({ x: 0, y: 0 })
    const p = page(widget('a', 'clock', 0, 0, 6, 3))
    expect(firstFree(p, 6, 3)).toEqual({ x: 6, y: 0 })
    expect(firstFree(p, 7, 3)).toEqual({ x: 0, y: 3 })
    expect(firstFree(page(widget('d', 'deck', 0, 0, 12, 6)), 1, 1)).toBeNull()
  })

  it('addWidget uses the default size, a unique id and refuses a second deck', () => {
    const p = frozen(page(widget('clock', 'clock', 0, 0, 6, 3)))
    const taken = new Set(['p', 'clock'])
    const added = addWidget(p, specOf('clock'), taken)!
    expect(added.widgets[1]).toEqual(widget('clock-2', 'clock', 6, 0, 6, 3))
    expect(added.widgets).toHaveLength(2)
    expect(taken).toEqual(new Set(['p', 'clock']))

    const deck = addWidget(page(), specOf('deck'), new Set())!
    expect(deck.widgets[0]).toEqual(widget('deck', 'deck', 0, 0, 12, 6))
    const small = page(widget('d', 'deck', 0, 0, 2, 1))
    expect(addWidget(small, { ...specOf('deck'), w: 2, h: 1 }, new Set(['d']))).toBeNull()

    expect(addWidget(deck, specOf('clock'), new Set())).toBeNull()
  })

  it('addWidget makes an id the agent accepts for a camel-case type', () => {
    const added = addWidget(page(), specOf('worldClock'), new Set())!
    expect(added.widgets[0].id).toBe('worldclock')
    expect(added.widgets[0].type).toBe('worldClock')
  })

  it('addWidget and duplicateWidget stop at 24 widgets, though the grid has room', () => {
    const battery = spec('battery', 2, 1, 2, 1)
    const specs = [...SPECS, battery]
    const widgets = Array.from({ length: 24 }, (_, i) =>
      widget(`b${i}`, 'battery', (i % 6) * 2, Math.floor(i / 6), 2, 1),
    )
    const full = frozen(page(...widgets))
    expect(firstFree(full, 2, 1)).not.toBeNull()
    expect(MAX_WIDGETS_PER_PAGE).toBe(24)
    expect(addWidget(full, battery, new Set())).toBeNull()
    expect(duplicateWidget(full, 'b0', specs, new Set())).toBeNull()

    const oneShort = frozen(page(...widgets.slice(1)))
    expect(addWidget(oneShort, battery, new Set())!.widgets).toHaveLength(24)
    expect(duplicateWidget(oneShort, 'b1', specs, new Set())!.widgets).toHaveLength(24)
  })

  it('removeWidget drops only that widget', () => {
    const p = two()
    expect(removeWidget(p, 'a').widgets).toEqual([widget('b', 'clock', 6, 0, 6, 3)])
    expect(p.widgets).toHaveLength(2)
  })

  it('duplicateWidget copies options and lands on the first free spot', () => {
    const zones = [{ label: 'Hanoi', tz: 'Asia/Ho_Chi_Minh' }]
    const p = frozen(page(widget('w', 'worldClock', 0, 0, 4, 2, { zones })))
    const copy = duplicateWidget(p, 'w', SPECS, new Set(['p', 'w']))!.widgets[1]
    expect(copy).toEqual(widget('worldclock', 'worldClock', 4, 0, 4, 2, { zones }))
    expect(copy.options.zones).not.toBe(zones)
  })

  it('duplicateWidget refuses a deck, a full page and an unknown widget', () => {
    const deck = page(widget('d', 'deck', 0, 0, 2, 1))
    expect(duplicateWidget(deck, 'd', SPECS, new Set(['d']))).toBeNull()
    const full = page(widget('a', 'clock', 0, 0, 12, 6))
    expect(duplicateWidget(full, 'a', SPECS, new Set(['a']))).toBeNull()
    expect(duplicateWidget(full, 'nope', SPECS, new Set())).toBeNull()
  })
})

describe('ids and templates', () => {
  it('uniqueId counts from 2', () => {
    expect(uniqueId('clock', new Set())).toBe('clock')
    expect(uniqueId('clock', new Set(['clock', 'clock-2']))).toBe('clock-3')
  })

  it('allIds collects page and widget ids', () => {
    const panel = { version: 1 as const, pages: [two(), { ...page(), id: 'q' }] }
    expect(allIds(panel)).toEqual(new Set(['p', 'a', 'b', 'q']))
  })

  it('pageFromTemplate names the page and widgets like the agent does', () => {
    const template: PageTemplate = frozen({
      id: 'home',
      name: 'Home',
      icon: 'home',
      widgets: [
        widget('home-worldclock', 'worldClock', 0, 0, 4, 2, { zones: [] }),
        widget('home-clock', 'clock', 4, 0, 4, 2),
        widget('home-clock-2', 'clock', 8, 0, 4, 2),
      ],
    })
    const taken = new Set(['home', 'home-2-clock'])
    expect(pageFromTemplate(template, taken)).toEqual({
      id: 'home-2',
      name: 'Home',
      icon: 'home',
      enabled: true,
      widgets: [
        widget('home-2-worldclock', 'worldClock', 0, 0, 4, 2, { zones: [] }),
        widget('home-2-clock-2', 'clock', 4, 0, 4, 2),
        widget('home-2-clock-3', 'clock', 8, 0, 4, 2),
      ],
    })
    expect(taken).toEqual(new Set(['home', 'home-2-clock']))
  })
})

describe('cellFromPoint', () => {
  const frame = { width: 1200, height: 600 }

  it('returns the cell containing the point', () => {
    expect(cellFromPoint(0, 0, frame)).toEqual({ x: 0, y: 0 })
    expect(cellFromPoint(99.9, 99.9, frame)).toEqual({ x: 0, y: 0 })
    expect(cellFromPoint(100, 100, frame)).toEqual({ x: 1, y: 1 })
    expect(cellFromPoint(650, 250, frame)).toEqual({ x: 6, y: 2 })
  })

  it('cellFromPoint clamps to 0..11 / 0..5', () => {
    expect(cellFromPoint(-50, -1, frame)).toEqual({ x: 0, y: 0 })
    expect(cellFromPoint(1200, 600, frame)).toEqual({ x: 11, y: 5 })
    expect(cellFromPoint(5000, 5000, frame)).toEqual({ x: 11, y: 5 })
  })
})
