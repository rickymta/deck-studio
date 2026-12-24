// Page-level edits and texts of the page editor, on top of the grid edits in panel.ts.
// Nothing here mutates its input.

import {
  MAX_WIDGETS_PER_PAGE,
  allIds,
  pageFromTemplate,
  uniqueId,
  type PageTemplate,
  type PanelConfig,
  type PanelPage,
  type WidgetSpec,
  type WidgetType,
} from './panel'

// Limits of crates/deckstudio-core/src/panel.rs.
export const MAX_PAGES = 16
export const MAX_NAME = 40
export const MAX_NOTE = 500
export const MAX_ZONES = 4
export const MAX_ZONE_LABEL = 20
const MAX_ID = 32

export const PAGE_ICONS = [
  'home',
  'gauge',
  'grid',
  'calendar',
  'music',
  'bolt',
  'code',
  'chat',
  'star',
  'heart',
  'sun',
  'moon',
] as const
export type PageIconName = (typeof PAGE_ICONS)[number]

export const LAST_SHOWN = 'At least one page must stay shown'

/** Id base for a name, short enough to take a `-123` suffix. */
export function slugId(name: string): string {
  const slug = name
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .slice(0, MAX_ID - 4)
    .replace(/^-|-$/g, '')
  return slug || 'page'
}

// ---------------------------------------------------------------- pages

export function blankPage(taken: Set<string>): PanelPage {
  const name = 'New page'
  return { id: uniqueId(slugId(name), taken), name, icon: 'grid', enabled: true, widgets: [] }
}

/** Puts the page at `from` at index `to`; the same panel when there is nothing to move. */
export function movePage(panel: PanelConfig, from: number, to: number): PanelConfig {
  const pages = [...panel.pages]
  if (from === to || !(from in pages) || !(to in pages)) return panel
  pages.splice(to, 0, ...pages.splice(from, 1))
  return { ...panel, pages }
}

/** Adds a copy right after page `id`. */
export function duplicatePage(panel: PanelConfig, id: string): PanelConfig {
  const at = panel.pages.findIndex((p) => p.id === id)
  if (at < 0) return panel
  const page = panel.pages[at]
  const taken = allIds(panel)
  const claim = (base: string) => {
    const next = uniqueId(base, taken)
    taken.add(next)
    return next
  }
  const suffix = ' copy'
  const name = [...page.name].slice(0, MAX_NAME - suffix.length).join('') + suffix
  const copy: PanelPage = {
    ...page,
    id: claim(slugId(name)),
    name,
    widgets: page.widgets.map((w) => ({
      ...w,
      id: claim(w.type.toLowerCase()),
      options: structuredClone(w.options),
    })),
  }
  return { ...panel, pages: [...panel.pages.slice(0, at + 1), copy, ...panel.pages.slice(at + 1)] }
}

/** The page with the widgets of a template; everything else about it stays. */
export function replaceWidgets(page: PanelPage, t: PageTemplate, taken: Set<string>): PanelPage {
  return { ...page, widgets: pageFromTemplate(t, taken).widgets }
}

/** True when hiding or deleting page `id` would leave the phone without a page. */
export function isLastShown(panel: PanelConfig, id: string): boolean {
  return !panel.pages.some((p) => p.enabled && p.id !== id)
}

/** Place of a page among those the phone shows; index -1 for a hidden one. */
export function enabledPosition(pages: PanelPage[], id: string): { index: number; count: number } {
  const shown = pages.filter((p) => p.enabled)
  return { index: shown.findIndex((p) => p.id === id), count: shown.length }
}

// ---------------------------------------------------------------- widgets

/** Why `addWidget` (or `duplicateWidget`) refused a widget of this type. */
export function addRefusal(page: PanelPage, type: WidgetType): string {
  if (page.widgets.length >= MAX_WIDGETS_PER_PAGE)
    return `A page can hold at most ${MAX_WIDGETS_PER_PAGE} widgets`
  if (type === 'deck' && page.widgets.some((w) => w.type === 'deck'))
    return 'This page already has a button grid'
  return 'No room on this page'
}

export function setOptions(page: PanelPage, id: string, patch: Record<string, unknown>): PanelPage {
  const widgets = page.widgets.map((w) =>
    w.id === id ? { ...w, options: { ...w.options, ...patch } } : w,
  )
  return { ...page, widgets }
}

/** Widget types whose name or description contains `query`, by group in catalog order. */
export function catalogGroups(
  specs: WidgetSpec[],
  query: string,
): { name: string; specs: WidgetSpec[] }[] {
  const wanted = query.trim().toLowerCase()
  const groups = new Map<string, WidgetSpec[]>()
  for (const spec of specs) {
    if (!`${spec.name}\n${spec.description}`.toLowerCase().includes(wanted)) continue
    groups.set(spec.group, [...(groups.get(spec.group) ?? []), spec])
  }
  return [...groups].map(([name, found]) => ({ name, specs: found }))
}

export type KeyEdit = { kind: 'move' | 'resize'; dx: number; dy: number } | { kind: 'remove' }

const ARROWS: Record<string, [dx: number, dy: number]> = {
  ArrowLeft: [-1, 0],
  ArrowRight: [1, 0],
  ArrowUp: [0, -1],
  ArrowDown: [0, 1],
}

/** What a key does to the selected widget, or null. */
export function keyEdit(key: string, shift: boolean): KeyEdit | null {
  if (key === 'Delete') return { kind: 'remove' }
  if (!Object.hasOwn(ARROWS, key)) return null
  const [dx, dy] = ARROWS[key]
  return { kind: shift ? 'resize' : 'move', dx, dy }
}

// ---------------------------------------------------------------- time zones

export interface Zone {
  label: string
  /** IANA time zone name. */
  tz: string
}

/** The city part of an IANA name, as a zone label. */
export function cityOf(tz: string): string {
  return tz.split('/').at(-1)!.replaceAll('_', ' ').slice(0, MAX_ZONE_LABEL)
}

/** The zone moved to `tz`; a label that only named the old city follows. */
export function zoneWithTz(zone: Zone, tz: string): Zone {
  const named = zone.label.trim() !== '' && zone.label !== cityOf(zone.tz)
  return { tz, label: named ? zone.label : cityOf(tz) }
}
