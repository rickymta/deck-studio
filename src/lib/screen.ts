// What phones show: the pages (panel.json) and the button sets (deck.json) their grids show,
// edited as one. A "button set" is a page of the deck. Nothing here mutates its input.

import {
  DEFAULT_FG,
  freshId,
  placeButton,
  type ButtonDef,
  type DeckConfig,
  type PageConfig,
} from './deck'
import { MAX_NAME, blankPage, replaceWidgets, slugId } from './pagesEdit'
import {
  addWidget,
  largestFree,
  allIds,
  pageFromTemplate,
  removeWidget,
  type PageTemplate,
  type PanelConfig,
  type PanelPage,
  type Widget,
  type WidgetSpec,
} from './panel'

export interface Screen {
  panel: PanelConfig
  deck: DeckConfig
}

// ---------------------------------------------------------------- reading

export const setOf = (deck: DeckConfig, id: string) => deck.pages.find((s) => s.id === id)
const homeSet = (deck: DeckConfig) => setOf(deck, deck.home)!

export const gridOf = (page: PanelPage) => page.widgets.find((w) => w.type === 'deck')

/** The set a grid names; empty when it follows the home set. */
export function namedSet(grid: Widget): string {
  return typeof grid.options.page === 'string' ? grid.options.page : ''
}

/** Whether a grid shows whichever set is the home set: it names none, or one that is gone. */
const follows = (deck: DeckConfig, grid: Widget) => !setOf(deck, namedSet(grid))

/** The set a grid shows. */
export const gridSet = (deck: DeckConfig, grid: Widget): PageConfig =>
  setOf(deck, namedSet(grid)) ?? homeSet(deck)

/** A set with everything around it, from the outermost one. */
export function ancestry(deck: DeckConfig, id: string): PageConfig[] {
  const path: PageConfig[] = []
  let at = setOf(deck, id)
  while (at && !path.includes(at)) {
    path.unshift(at)
    at = at.parent === null ? undefined : setOf(deck, at.parent)
  }
  return path
}

const isInside = (deck: DeckConfig, id: string, outer: string) =>
  ancestry(deck, id).some((s) => s.id === outer)

/** A set and all the folders in it. */
const family = (deck: DeckConfig, id: string) => deck.pages.filter((s) => isInside(deck, s.id, id))

/** The pages whose grid shows this very set. */
export function pagesShowing({ panel, deck }: Screen, setId: string): PanelPage[] {
  return panel.pages.filter((page) => {
    const grid = gridOf(page)
    return grid !== undefined && gridSet(deck, grid).id === setId
  })
}

/** The pages whose grid follows the home set. */
export function homeFollowers({ panel, deck }: Screen): PanelPage[] {
  return panel.pages.filter((page) => {
    const grid = gridOf(page)
    return grid !== undefined && follows(deck, grid)
  })
}

/** The sets in the order of their tree, each with its depth. */
export function setTree(deck: DeckConfig): { set: PageConfig; depth: number }[] {
  const from = (parent: string | null, depth: number): { set: PageConfig; depth: number }[] =>
    deck.pages
      .filter((s) => s.parent === parent)
      .flatMap((set) => [{ set, depth }, ...from(set.id, depth + 1)])
  return from(null, 0)
}

const INDENT = '\u2003'

/** Choices for the set of a grid; `current` stays listed when it is gone. */
export function setChoices(deck: DeckConfig, current: string) {
  const choices = [
    { value: '', label: `Home set (${homeSet(deck).name})` },
    ...setTree(deck).map(({ set, depth }) => ({
      value: set.id,
      label: INDENT.repeat(depth) + set.name,
    })),
  ]
  if (!choices.some((c) => c.value === current))
    choices.push({ value: current, label: `${current} (missing)` })
  return choices
}

/** Where a set can be moved: '' is the top level. */
export function parentChoices(deck: DeckConfig, id: string) {
  return [
    { value: '', label: 'Not in a folder' },
    ...setTree(deck)
      .filter(({ set }) => !isInside(deck, set.id, id))
      .map(({ set, depth }) => ({ value: set.id, label: INDENT.repeat(depth) + set.name })),
  ]
}

// ---------------------------------------------------------------- what is open

/** What the editor shows: a page, or a set that no page shows. */
export interface View {
  page: string | null
  /** The set to show in the grid; null for the one the page's grid starts with. */
  set: string | null
}

export interface OpenView {
  page: PanelPage | null
  grid: Widget | null
  /** The set whose buttons are on the phone. */
  set: PageConfig | null
  /** From the set the grid starts with (or the outermost one) to `set`. */
  crumbs: PageConfig[]
}

/** The view in this version of the screen: what is gone falls back to what is there. */
export function resolveView(screen: Screen, view: View): OpenView {
  const { panel, deck } = screen
  if (view.page === null && view.set !== null) {
    const crumbs = ancestry(deck, view.set)
    const set = crumbs.at(-1)
    if (set) return { page: null, grid: null, set, crumbs }
  }
  const page = panel.pages.find((p) => p.id === view.page) ?? panel.pages[0]
  const grid = gridOf(page) ?? null
  if (!grid) return { page, grid, set: null, crumbs: [] }
  const first = gridSet(deck, grid)
  const path = view.set === null ? [] : ancestry(deck, view.set)
  const at = path.indexOf(first)
  const crumbs = at < 0 ? [first] : path.slice(at)
  return { page, grid, set: crumbs.at(-1)!, crumbs }
}

/**
 * How to show a set for editing: on the open page if its grid leads there, else on the first
 * page that does, else on its own.
 */
export function openSet(screen: Screen, setId: string, openPage: string | null): View {
  const { panel, deck } = screen
  const leads = (page: PanelPage) => {
    const grid = gridOf(page)
    return grid !== undefined && isInside(deck, setId, gridSet(deck, grid).id)
  }
  const shows = pagesShowing(screen, setId)
  const page =
    panel.pages.find((p) => p.id === openPage && leads(p)) ?? shows[0] ?? panel.pages.find(leads)
  return page ? { page: page.id, set: setId } : { page: null, set: setId }
}

// ---------------------------------------------------------------- sets

const ids = (deck: DeckConfig) => new Set(deck.pages.map((s) => s.id))

/** Copies buttons with ids that `taken` does not have, and adds the new ids to it. */
function claimButtons(buttons: ButtonDef[], taken: Set<string>): ButtonDef[] {
  return buttons.map((b) => {
    const id = freshId(taken, b.id)
    taken.add(id)
    return { ...structuredClone(b), id }
  })
}
const buttonIds = (deck: DeckConfig) =>
  new Set(deck.pages.flatMap((s) => s.buttons.map((b) => b.id)))

/** A new empty set; a folder when it has a parent. */
export function addSet(
  deck: DeckConfig,
  name: string,
  parent: string | null = null,
): { deck: DeckConfig; id: string } {
  const id = freshId(ids(deck), slugId(name))
  const set: PageConfig = { id, name, parent, rows: 2, cols: 4, buttons: [] }
  return { deck: { ...deck, pages: [...deck.pages, set] }, id }
}

/** Copies a set with the folders in it. Buttons that lead into the original lead into the copy. */
export function duplicateSet(deck: DeckConfig, id: string): { deck: DeckConfig; id: string } {
  const taken = ids(deck)
  const buttons = buttonIds(deck)
  const originals = family(deck, id)
  const copies = new Map<string, string>()
  for (const set of originals) {
    const next = freshId(taken, set.id)
    taken.add(next)
    copies.set(set.id, next)
  }
  const pages = originals.map((set) => ({
    ...set,
    id: copies.get(set.id)!,
    name: set.id === id ? `${set.name} copy` : set.name,
    parent: set.id === id ? set.parent : copies.get(set.parent!)!,
    buttons: claimButtons(set.buttons, buttons).map((b) => {
      const target = b.action.type === 'page' ? copies.get(b.action.target ?? '') : undefined
      return target && b.action.type === 'page' ? { ...b, action: { ...b.action, target } } : b
    }),
  }))
  return { deck: { ...deck, pages: [...deck.pages, ...pages] }, id: copies.get(id)! }
}

const quoted = (names: string[]) => names.map((n) => `“${n}”`).join(', ')

/** Why a set (with the folders in it) cannot be deleted, or null when nothing uses it. */
export function deleteRefusal(screen: Screen, setId: string): string | null {
  const { deck } = screen
  const going = new Set(family(deck, setId).map((s) => s.id))
  if (going.has(deck.home)) return 'It is the home set.'
  const pages = [...going].flatMap((id) => pagesShowing(screen, id))
  if (pages.length > 0) return `It is on ${quoted(pages.map((p) => p.name))}.`
  const leading = deck.pages
    .filter((s) => !going.has(s.id))
    .filter((s) =>
      s.buttons.some((b) => b.action.type === 'page' && going.has(b.action.target ?? '')),
    )
  if (leading.length > 0) return `A button in ${quoted(leading.map((s) => s.name))} opens it.`
  return null
}

/** Deletes a set with the folders in it; the same screen when something still uses it. */
export function deleteSet(screen: Screen, setId: string): Screen {
  if (deleteRefusal(screen, setId) !== null) return screen
  const going = family(screen.deck, setId)
  const pages = screen.deck.pages.filter((s) => !going.includes(s))
  return { ...screen, deck: { ...screen.deck, pages } }
}

// ---------------------------------------------------------------- pages

const putPage = (panel: PanelConfig, next: PanelPage): PanelConfig => ({
  ...panel,
  pages: panel.pages.map((p) => (p.id === next.id ? next : p)),
})

/** Makes the grid of a page show a set of the deck; '' follows the home set. */
export function chooseSet(screen: Screen, pageId: string, setId: string): Screen {
  const page = screen.panel.pages.find((p) => p.id === pageId)
  const grid = page && gridOf(page)
  if (!grid) return screen
  // The agent leaves out an empty choice, too: choosing it again is then no change.
  const options = { ...grid.options, page: setId }
  if (setId === '') delete (options as Record<string, unknown>).page
  const widgets = page.widgets.map((w) => (w === grid ? { ...grid, options } : w))
  return { ...screen, panel: putPage(screen.panel, { ...page, widgets }) }
}

/** Gives the grid of a page a new empty set, named after the page. */
export function newSetFor(screen: Screen, pageId: string): Screen {
  const page = screen.panel.pages.find((p) => p.id === pageId)
  if (!page || !gridOf(page)) return screen
  const { deck, id } = addSet(screen.deck, page.name)
  return chooseSet({ ...screen, deck }, pageId, id)
}

/** Adds a button grid with a set of its own; null when the page has no place for one. */
export function addGrid(screen: Screen, pageId: string, spec: WidgetSpec): Screen | null {
  const page = screen.panel.pages.find((p) => p.id === pageId)
  const size = page && largestFree(page, spec)
  const next = size && addWidget(page, { ...spec, ...size }, allIds(screen.panel))
  return next ? newSetFor({ ...screen, panel: putPage(screen.panel, next) }, pageId) : null
}

/** Makes sure the grid of a page made from a template has the set it was made for. */
function withTemplateSet(screen: Screen, pageId: string, templateSets: PageConfig[]): Screen {
  const page = screen.panel.pages.find((p) => p.id === pageId)
  const grid = page && gridOf(page)
  if (!grid) return screen
  const wanted = namedSet(grid)
  if (setOf(screen.deck, wanted)) return screen
  const set = templateSets.find((s) => s.id === wanted)
  if (!set) return newSetFor(screen, pageId)
  const added = { ...set, buttons: claimButtons(set.buttons, buttonIds(screen.deck)) }
  return { ...screen, deck: { ...screen.deck, pages: [...screen.deck.pages, added] } }
}

/** Adds a page at the end, blank or from a template. */
export function addPageFrom(
  screen: Screen,
  template: PageTemplate | null,
  templateSets: PageConfig[],
): { screen: Screen; id: string } {
  const taken = allIds(screen.panel)
  const page = template ? pageFromTemplate(template, taken) : blankPage(taken)
  const panel = { ...screen.panel, pages: [...screen.panel.pages, page] }
  return { screen: withTemplateSet({ ...screen, panel }, page.id, templateSets), id: page.id }
}

/** Replaces the widgets of a page with those of a template. */
export function replaceWith(
  screen: Screen,
  pageId: string,
  template: PageTemplate,
  templateSets: PageConfig[],
): Screen {
  const page = screen.panel.pages.find((p) => p.id === pageId)
  if (!page) return screen
  const next = replaceWidgets(page, template, allIds(screen.panel))
  return withTemplateSet({ ...screen, panel: putPage(screen.panel, next) }, pageId, templateSets)
}

/** Changes the name or icon of a page. Its set follows the name if only it had that name. */
export function editPage(
  screen: Screen,
  pageId: string,
  patch: Partial<Pick<PanelPage, 'name' | 'icon'>>,
): Screen {
  const page = screen.panel.pages.find((p) => p.id === pageId)
  if (!page) return screen
  const next = { ...screen, panel: putPage(screen.panel, { ...page, ...patch }) }
  const grid = gridOf(page)
  const set = grid && gridSet(screen.deck, grid)
  if (patch.name === undefined || !set || set.name !== page.name) return next
  if (pagesShowing(screen, set.id).length > 1) return next
  const pages = screen.deck.pages.map((s) => (s === set ? { ...s, name: patch.name! } : s))
  return { ...next, deck: { ...screen.deck, pages } }
}

/** What to take off the phone: a page, all its widgets, or one of them. */
export type Removal =
  | { kind: 'page'; page: string }
  | { kind: 'widgets'; page: string }
  | { kind: 'widget'; page: string; widget: string }

/** The set of a grid that goes stays; see `orphanedSet`. */
export function remove(screen: Screen, what: Removal): Screen {
  const { panel } = screen
  const page = panel.pages.find((p) => p.id === what.page)
  if (!page) return screen
  if (what.kind === 'page') {
    return { ...screen, panel: { ...panel, pages: panel.pages.filter((p) => p !== page) } }
  }
  const next = what.kind === 'widgets' ? { ...page, widgets: [] } : removeWidget(page, what.widget)
  return { ...screen, panel: putPage(panel, next) }
}

/** The set that nothing would use after `after` took the grid of a page away, if any. */
export function orphanedSet(before: Screen, after: Screen, pageId: string): PageConfig | null {
  const page = before.panel.pages.find((p) => p.id === pageId)
  const grid = page && gridOf(page)
  if (!grid) return null
  const set = gridSet(before.deck, grid)
  return deleteRefusal(after, set.id) === null ? set : null
}

/** Adds a page that is one large grid with a set of the deck. */
export function addPageForSet(
  screen: Screen,
  setId: string,
  spec: WidgetSpec,
): { screen: Screen; id: string } {
  const blank = blankPage(allIds(screen.panel))
  const name = [...(setOf(screen.deck, setId)?.name.trim() || blank.name)]
    .slice(0, MAX_NAME)
    .join('')
  const page = addWidget({ ...blank, name }, spec, allIds(screen.panel)) ?? blank
  const panel = { ...screen.panel, pages: [...screen.panel.pages, page] }
  return { screen: chooseSet({ ...screen, panel }, page.id, setId), id: page.id }
}

// ---------------------------------------------------------------- buttons

/** Whether a button can be put in a slot without replacing one. */
export const isEmptySlot = (set: PageConfig, slot: number) =>
  slot < set.rows * set.cols &&
  !(set.parent !== null && slot === 0) &&
  !set.buttons.some((b) => b.slot === slot)

/** The first slot a new button can go to, or null. */
export function firstEmptySlot(set: PageConfig): number | null {
  for (let slot = 0; slot < set.rows * set.cols; slot++) {
    if (isEmptySlot(set, slot)) return slot
  }
  return null
}

/**
 * Puts a new button in a slot, or says why not. The user may have edited the deck since the
 * slot was picked: `wasFree` tells whether it had no button then.
 */
export function placeNew(
  deck: DeckConfig,
  setId: string,
  slot: number,
  button: ButtonDef,
  wasFree: boolean,
): DeckConfig | string {
  const set = setOf(deck, setId)
  if (!set) return 'The button set was deleted meanwhile, so the button was not added.'
  if (slot >= set.rows * set.cols)
    return 'That slot no longer exists (the grid was resized), so the button was not added.'
  if (wasFree && set.buttons.some((b) => b.slot === slot))
    return 'That slot is now taken, so the button was not added. Pick another slot and try again.'
  const next = placeButton(deck, setId, slot, button)
  return next === deck ? 'The first slot of a folder is for the Back button.' : next
}

/** A button to fill in from scratch. */
export const EMPTY_BUTTON: ButtonDef = {
  ...{ id: 'button', slot: 0, label: 'New button', face: { kind: 'none' }, mode: 'tap' },
  ...{ bg: '#1F2937', fg: DEFAULT_FG, action: { type: 'hotkey', chord: '' }, state: null },
}
