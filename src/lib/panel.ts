// Widget pages: the shape of `panel.json` and the editor's grid geometry.
// Mirrors crates/deckstudio-core/src/panel.rs; nothing here mutates its input.

export const GRID = { cols: 12, rows: 6 } as const
export const MAX_WIDGETS_PER_PAGE = 24

export type WidgetType =
  | 'clock'
  | 'worldClock'
  | 'countdown'
  | 'calendar'
  | 'weather'
  | 'todo'
  | 'note'
  | 'battery'
  | 'metric'
  | 'chart'
  | 'memory'
  | 'processes'
  | 'media'
  | 'speaker'
  | 'deck'

export interface Rect {
  x: number
  y: number
  w: number
  h: number
}

export interface Widget extends Rect {
  id: string
  type: WidgetType
  options: Record<string, unknown>
}

export interface PanelPage {
  id: string
  name: string
  icon: string
  enabled: boolean
  widgets: Widget[]
}

export interface PanelConfig {
  version: 1
  pages: PanelPage[]
}

/** Catalog entry of a widget type; sizes are in grid cells. */
export interface WidgetSpec {
  type: WidgetType
  name: string
  group: string
  description: string
  w: number
  h: number
  minW: number
  minH: number
  /** Id of the plugin it belongs to; phones do not get it while that is off. */
  plugin: string | null
}

export interface PageTemplate {
  id: string
  name: string
  icon: string
  widgets: Widget[]
}

// ---------------------------------------------------------------- geometry

export function overlaps(a: Rect, b: Rect): boolean {
  return a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}

export function inGrid(r: Rect): boolean {
  return (
    [r.x, r.y, r.w, r.h].every(Number.isInteger) &&
    r.x >= 0 &&
    r.y >= 0 &&
    r.w >= 1 &&
    r.h >= 1 &&
    r.x + r.w <= GRID.cols &&
    r.y + r.h <= GRID.rows
  )
}

/** Why `rect` cannot be the place of widget `id` on `page` (ignoring that widget itself), or null. */
export function placementError(
  page: PanelPage,
  id: string,
  rect: Rect,
  spec: WidgetSpec,
): 'grid' | 'min' | 'overlap' | null {
  if (!inGrid(rect)) return 'grid'
  if (rect.w < spec.minW || rect.h < spec.minH) return 'min'
  if (page.widgets.some((other) => other.id !== id && overlaps(rect, other))) return 'overlap'
  return null
}

/** Row-major first free top-left for a w×h rect, or null when the page is full. */
export function firstFree(page: PanelPage, w: number, h: number): { x: number; y: number } | null {
  for (let y = 0; y + h <= GRID.rows; y++) {
    for (let x = 0; x + w <= GRID.cols; x++) {
      if (!page.widgets.some((other) => overlaps({ x, y, w, h }, other))) return { x, y }
    }
  }
  return null
}

/** The largest free size for a widget, up to its usual one; null when not even the least fits. */
export function largestFree(page: PanelPage, spec: WidgetSpec): { w: number; h: number } | null {
  let best: { w: number; h: number } | null = null
  for (let w = spec.w; w >= spec.minW; w--) {
    for (let h = spec.h; h >= spec.minH; h--) {
      if ((!best || w * h > best.w * best.h) && firstFree(page, w, h)) best = { w, h }
    }
  }
  return best
}

// ---------------------------------------------------------------- editing

function place(page: PanelPage, id: string, change: Partial<Rect>, specs: WidgetSpec[]): PanelPage {
  const widget = page.widgets.find((w) => w.id === id)
  const spec = specs.find((s) => s.type === widget?.type)
  if (!widget || !spec) return page
  const next = { ...widget, ...change }
  if (placementError(page, id, next, spec)) return page
  return { ...page, widgets: page.widgets.map((w) => (w === widget ? next : w)) }
}

/** The same `page` object when the move is refused. */
export function moveWidget(
  page: PanelPage,
  id: string,
  x: number,
  y: number,
  specs: WidgetSpec[],
): PanelPage {
  return place(page, id, { x, y }, specs)
}

/** The same `page` object when the resize is refused. */
export function resizeWidget(
  page: PanelPage,
  id: string,
  w: number,
  h: number,
  specs: WidgetSpec[],
): PanelPage {
  return place(page, id, { w, h }, specs)
}

const isFull = (page: PanelPage) => page.widgets.length >= MAX_WIDGETS_PER_PAGE
const hasDeck = (page: PanelPage) => page.widgets.some((w) => w.type === 'deck')

/** Ids allow only a-z, 0-9 and `-`, so a camel-case type is lowercased. */
const idBase = (type: WidgetType) => type.toLowerCase()

/** Null when the page has no room or 24 widgets, or already has the one deck it may have. */
export function addWidget(page: PanelPage, spec: WidgetSpec, taken: Set<string>): PanelPage | null {
  if (isFull(page) || (spec.type === 'deck' && hasDeck(page))) return null
  const at = firstFree(page, spec.w, spec.h)
  if (!at) return null
  const widget: Widget = {
    id: uniqueId(idBase(spec.type), taken),
    type: spec.type,
    ...at,
    w: spec.w,
    h: spec.h,
    options: {},
  }
  return { ...page, widgets: [...page.widgets, widget] }
}

export function removeWidget(page: PanelPage, id: string): PanelPage {
  return { ...page, widgets: page.widgets.filter((w) => w.id !== id) }
}

/** A copy at the first free spot of the same size; null when it cannot be placed. */
export function duplicateWidget(
  page: PanelPage,
  id: string,
  specs: WidgetSpec[],
  taken: Set<string>,
): PanelPage | null {
  const widget = page.widgets.find((w) => w.id === id)
  const spec = specs.find((s) => s.type === widget?.type)
  if (!widget || !spec || widget.type === 'deck' || isFull(page)) return null
  const at = firstFree(page, widget.w, widget.h)
  if (!at) return null
  const copy: Widget = {
    ...widget,
    ...at,
    id: uniqueId(idBase(widget.type), taken),
    options: structuredClone(widget.options),
  }
  if (placementError(page, copy.id, copy, spec)) return null
  return { ...page, widgets: [...page.widgets, copy] }
}

// ---------------------------------------------------------------- ids and templates

/** `base`, or `base-2`, `base-3`, …: the first that is not in `taken`. */
export function uniqueId(base: string, taken: Set<string>): string {
  let id = base
  for (let n = 2; taken.has(id); n++) id = `${base}-${n}`
  return id
}

/** Every page and widget id in the panel. */
export function allIds(panel: PanelConfig): Set<string> {
  return new Set(panel.pages.flatMap((p) => [p.id, ...p.widgets.map((w) => w.id)]))
}

/** An enabled page from a template, with ids unique against `taken`. */
export function pageFromTemplate(t: PageTemplate, taken: Set<string>): PanelPage {
  const used = new Set(taken)
  const claim = (base: string) => {
    const id = uniqueId(base, used)
    used.add(id)
    return id
  }
  const id = claim(t.id)
  const widgets = t.widgets.map((w) => ({
    ...w,
    id: claim(`${id}-${idBase(w.type)}`),
    options: structuredClone(w.options),
  }))
  return { id, name: t.name, icon: t.icon, enabled: true, widgets }
}
