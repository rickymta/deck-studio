import { useCallback, useEffect, useMemo, useRef, useState, type MouseEvent } from 'react'
import {
  copyButton,
  findPage,
  firstMissingObsField,
  firstMissingTemplateField,
  isIssue,
  moveButton,
  buttonFromPreset,
  removeButton,
  renamePage,
  setGrid,
  updateButtonById,
  type ButtonDef,
  type DeckConfig,
  type DeckIssue,
  type FocusField,
  type Preset,
} from '../../lib/deck'
import { SOUND_FILTER, importSound, listPresets, pickFile } from '../../lib/deckApi'
import type { SectionActions } from '../../lib/dirty'
import {
  LAST_SHOWN,
  MAX_PAGES,
  addRefusal,
  duplicatePage,
  enabledPosition,
  isLastShown,
  movePage,
  setOptions,
} from '../../lib/pagesEdit'
import {
  addWidget,
  allIds,
  duplicateWidget,
  moveWidget,
  resizeWidget,
  type PageTemplate,
  type PanelPage,
  type WidgetSpec,
} from '../../lib/panel'
import { panelTemplates, templateButtonSets, widgetCatalog } from '../../lib/panelApi'
import { isDrag } from '../../lib/phoneFrame'
import { buttonOff, offeredSpecs, widgetOff, type OffPlugins } from '../../lib/plugins'
import {
  EMPTY_BUTTON,
  addGrid,
  addPageForSet,
  addPageFrom,
  chooseSet,
  deleteSet,
  editPage,
  firstEmptySlot,
  isEmptySlot,
  newSetFor,
  openSet,
  orphanedSet,
  pagesShowing,
  placeNew,
  remove,
  replaceWith,
  resolveView,
  type Screen,
  type View,
} from '../../lib/screen'
import { usePreviewData } from '../../lib/usePreviewData'
import { useScreen } from '../../lib/useScreen'
import Alert from '../Alert'
import Inspector from '../buttons/Inspector'
import PhoneCanvas from '../pages/PhoneCanvas'
import TemplateDialog from '../pages/TemplateDialog'
import WidgetInspector from '../pages/WidgetInspector'
import Button from '../ui/Button'
import Dialog from '../ui/Dialog'
import type { MenuItem } from '../ui/Menu'
import AddPanel, { type AddTab } from './AddPanel'
import ButtonSets from './ButtonSets'
import GridSettings from './GridSettings'
import PageTabs from './PageTabs'
import RenamePage from './RenamePage'
import SetSize from './SetSize'

interface Library {
  specs: WidgetSpec[]
  templates: PageTemplate[]
  templateSets: DeckConfig['pages']
}

/** Buttons are kept by id: after an undo another one may be in their slot. */
type Selection =
  | { kind: 'widget'; id: string }
  | { kind: 'button'; set: string; id: string }
  | { kind: 'empty'; set: string; slot: number }
  | null

/** A change that asks first. */
interface Question {
  title: string
  text: string
  action: string
  /** The page whose grid may go. */
  page: string
  /** Applied to the draft of the moment of the answer. */
  apply: (screen: Screen) => Screen
  /** The page to open afterwards. */
  open?: string
}

type OpenDialog = 'new' | 'replace' | 'rename' | 'sets' | Question

/** From here on the column stands beside the phone; Tailwind's `min-[1100px]` below. */
const BESIDE = '(min-width: 1100px)'
/** Longer than a double click, which would miss a phone that has scrolled away. */
const SCROLL_MS = 400

const typesText = (el: Element | null) =>
  el instanceof HTMLTextAreaElement ||
  (el instanceof HTMLInputElement &&
    !['checkbox', 'radio', 'range', 'color', 'button'].includes(el.type))

interface Props {
  active: boolean
  /** Parts of the app that are off, whose widgets and buttons phones do not get. */
  off: OffPlugins
  onActions: (actions: SectionActions) => void
}

/** The editor of what phones show: pages, widgets and buttons, in one draft. */
export default function ScreenSection({ active, off, onActions }: Props) {
  const editor = useScreen()
  const { screen, dirty, saving, canUndo, canRedo, newest, commit, undo, redo, revert, save } =
    editor
  const [library, setLibrary] = useState<Library | null>(null)
  const [libraryError, setLibraryError] = useState<string | null>(null)
  const [presets, setPresets] = useState<Preset[]>([])
  const [view, setView] = useState<View>({ page: null, set: null })
  const [selection, setSelection] = useState<Selection>(null)
  const [tab, setTab] = useState<AddTab>('widgets')
  const [notice, setNotice] = useState<string | null>(null)
  const [focusField, setFocusField] = useState<FocusField | null>(null)
  const [dialog, setDialog] = useState<OpenDialog | null>(null)
  const [alsoSet, setAlsoSet] = useState(false)
  const [allowing, setAllowing] = useState(false)
  const live = usePreviewData(active)
  const column = useRef<HTMLDivElement>(null)
  const pressed = useRef({ x: 0, y: 0 })
  const scrolling = useRef<ReturnType<typeof setTimeout> | undefined>(undefined)

  const loadLibrary = useCallback(() => {
    Promise.all([widgetCatalog(), panelTemplates(), templateButtonSets()])
      .then(([specs, templates, templateSets]) => {
        setLibrary({ specs, templates, templateSets })
        setLibraryError(null)
      })
      .catch((e: unknown) => setLibraryError(String(e)))
    listPresets()
      .then(setPresets)
      .catch((e: unknown) => setNotice(`Cannot load the ready-made buttons: ${String(e)}`))
  }, [])
  useEffect(loadLibrary, [loadLibrary])

  useEffect(() => {
    onActions({
      ...{ dirty, saving, revert },
      save: () => void save(),
      undo: canUndo ? undo : null,
      redo: canRedo ? redo : null,
    })
  }, [onActions, dirty, saving, canUndo, canRedo, undo, redo, revert, save])

  useEffect(() => {
    if (!active) return
    const onKey = (e: KeyboardEvent) => {
      if (e.defaultPrevented || !(e.ctrlKey || e.metaKey) || e.altKey) return
      if (document.querySelector('dialog[open]')) return
      const key = e.key.toLowerCase()
      const field = document.activeElement
      if (key === 's' && !e.shiftKey) {
        e.preventDefault()
        // Some fields apply what was typed when they are left.
        if (field instanceof HTMLElement && typesText(field)) {
          field.blur()
          field.focus()
        }
        void save()
      } else if ((key === 'z' || key === 'y') && !typesText(field)) {
        e.preventDefault()
        if (key === 'z' && !e.shiftKey) undo()
        else redo()
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [active, save, undo, redo])
  useEffect(() => () => clearTimeout(scrolling.current), [])

  const savedButtons = useMemo(
    () => new Set(editor.saved?.deck.pages.flatMap((s) => s.buttons.map((b) => b.id))),
    [editor.saved],
  )

  const loadError = editor.loadError ?? libraryError
  if (loadError) {
    return (
      <div>
        <Alert message={loadError} />
        <Button
          onClick={() => {
            editor.load()
            loadLibrary()
          }}
          className="mt-3"
        >
          Retry
        </Button>
      </div>
    )
  }
  if (!screen || !library) return <p className="text-sm text-muted">Loading…</p>

  const { specs, templates, templateSets } = library
  const { panel, deck } = screen
  const { page, grid, set, crumbs } = resolveView(screen, view)
  const here = selection && selection.kind !== 'widget' && selection.set === set?.id
  const button =
    here && selection.kind === 'button'
      ? set?.buttons.find((b) => b.id === selection.id)
      : undefined
  const empty =
    here && selection.kind === 'empty' && set && isEmptySlot(set, selection.slot)
      ? selection.slot
      : null
  const slot = button?.slot ?? empty
  const widget =
    selection?.kind === 'widget' ? page?.widgets.find((w) => w.id === selection.id) : undefined
  const spec = specs.find((s) => s.type === widget?.type)
  const gridSpec = specs.find((s) => s.type === 'deck')
  const data = { ...live, deck, off }

  // ------------------------------------------------------------- what is open

  const select = (next: Selection) => {
    setSelection(next)
    setFocusField(null)
    setNotice(null)
  }
  const go = (next: View) => {
    setView(next)
    select(null)
    clearTimeout(scrolling.current)
  }
  const showSet = (id: string, on: Screen = screen) => go(openSet(on, id, page?.id ?? null))
  /** Selects what is in a slot of the newest draft. */
  const selectSlot = (at: number, setId = set?.id) => {
    if (setId === undefined) return
    const id = findPage(newestDeck(), setId)?.buttons.find((b) => b.slot === at)?.id
    select(id ? { kind: 'button', set: setId, id } : { kind: 'empty', set: setId, slot: at })
    setTab('buttons')
  }
  const showIssue = ({ pageId, buttonId }: DeckIssue) => {
    if (!pageId) return
    showSet(pageId)
    const at = findPage(deck, pageId)?.buttons.find((b) => b.id === buttonId)
    if (at) selectSlot(at.slot, pageId)
  }

  // ------------------------------------------------------------- pages and widgets

  const change = (next: Screen, key?: string) => {
    commit(next, key)
    setNotice(null)
  }
  const putPage = (next: PanelPage) => {
    // A refused edit returns the same page.
    if (!page || next === page) return
    change({
      ...screen,
      panel: { ...panel, pages: panel.pages.map((p) => (p === page ? next : p)) },
    })
  }
  const move = (id: string, x: number, y: number) =>
    page && putPage(moveWidget(page, id, x, y, specs))
  const resize = (id: string, w: number, h: number) =>
    page && putPage(resizeWidget(page, id, w, h, specs))
  const removeOne = (id: string) => {
    if (!page) return
    change(remove(screen, { kind: 'widget', page: page.id, widget: id }))
    select(null)
  }
  const addGridHere = () => {
    if (!page || !gridSpec) return
    const next = addGrid(screen, page.id, gridSpec)
    if (!next) return setNotice(addRefusal(page, 'deck'))
    change(next)
    select(null)
    setTab('buttons')
  }
  const placeWidget = (next: PanelPage | null, type: WidgetSpec['type']) => {
    if (!page) return
    if (!next) return setNotice(addRefusal(page, type))
    putPage(next)
    select({ kind: 'widget', id: next.widgets.at(-1)!.id })
  }
  const addNewPage = (template: PageTemplate | null) => {
    const next = addPageFrom(screen, template, templateSets)
    change(next.screen)
    go({ page: next.id, set: null })
    setTab(resolveView(next.screen, { page: next.id, set: null }).grid ? 'buttons' : 'widgets')
    setDialog(null)
  }
  const ask = (question: Question) => {
    setAlsoSet(false)
    setDialog(question)
  }
  const orphan =
    dialog && typeof dialog === 'object'
      ? orphanedSet(screen, dialog.apply(screen), dialog.page)
      : null
  const answer = ({ apply, open }: Question) => {
    const next = apply(newest.current ?? screen)
    change(alsoSet && orphan ? deleteSet(next, orphan.id) : next)
    if (open) go({ page: open, set: null })
    else select(null)
    setDialog(null)
  }

  const index = page ? panel.pages.indexOf(page) : -1
  const only = page !== null && isLastShown(panel, page.id) ? LAST_SHOWN : null
  const menu: MenuItem[] = page
    ? [
        { label: 'Name and icon…', onSelect: () => setDialog('rename') },
        page.enabled
          ? {
              label: 'Hide on phone',
              disabled: only,
              onSelect: () => putPage({ ...page, enabled: false }),
            }
          : { label: 'Show on phone', onSelect: () => putPage({ ...page, enabled: true }) },
        {
          label: 'Move left',
          disabled: index === 0 ? 'It is the first page' : null,
          onSelect: () => change({ ...screen, panel: movePage(panel, index, index - 1) }),
        },
        {
          label: 'Move right',
          disabled: index === panel.pages.length - 1 ? 'It is the last page' : null,
          onSelect: () => change({ ...screen, panel: movePage(panel, index, index + 1) }),
        },
        {
          label: 'Duplicate',
          disabled: panel.pages.length >= MAX_PAGES ? `At most ${MAX_PAGES} pages` : null,
          onSelect: () => {
            const next = duplicatePage(panel, page.id)
            change({ ...screen, panel: next })
            go({ page: next.pages[index + 1].id, set: null })
          },
        },
        { label: 'Replace with a template…', onSelect: () => setDialog('replace') },
        {
          label: 'Remove all widgets…',
          disabled: page.widgets.length === 0 ? 'The page is empty' : null,
          onSelect: () =>
            ask({
              title: 'Remove all widgets?',
              text: `All widgets on “${page.name}” will be removed.`,
              action: 'Remove all',
              page: page.id,
              apply: (now) => remove(now, { kind: 'widgets', page: page.id }),
            }),
        },
        {
          label: 'Delete page…',
          danger: true,
          disabled: only,
          onSelect: () =>
            ask({
              title: 'Delete page?',
              text: `“${page.name}” and its widgets will be removed.`,
              action: 'Delete page',
              page: page.id,
              apply: (now) => remove(now, { kind: 'page', page: page.id }),
              open: (panel.pages[index + 1] ?? panel.pages[index - 1])?.id,
            }),
        },
      ]
    : []

  // ------------------------------------------------------------- buttons

  const changeDeck = (next: DeckConfig | DeckIssue, key?: string) => {
    if (isIssue(next)) setNotice(next.message)
    else change({ ...(newest.current ?? screen), deck: next }, key)
  }
  /** Of the newest draft: some edits come after an await. */
  const newestDeck = () => (newest.current ?? screen).deck
  const moveTo = (from: number, to: number, copy: boolean) => {
    if (!set) return
    const base = newestDeck()
    const next = (copy ? copyButton : moveButton)(base, set.id, from, to)
    if (next === base) return setNotice('That button cannot go there.')
    changeDeck(next)
    selectSlot(to)
  }
  const deleteButton = (at: number) => {
    if (!set) return
    changeDeck(removeButton(newestDeck(), set.id, at))
    select(null)
  }
  /** Puts a new button on the phone, in `target` or in the selected or first empty slot. */
  const place = async (from: ButtonDef, target: number | null, edit: boolean) => {
    if (!set) return
    const at = target ?? empty ?? firstEmptySlot(set)
    if (at === null)
      return setNotice(
        'Every slot is taken. Drag it onto a button to replace that one, or add rows or columns below the phone.',
      )
    const wasFree = !set.buttons.some((b) => b.slot === at)
    let made = from
    if (made.action.type === 'sound' && made.action.hash === '') {
      try {
        const path = await pickFile(SOUND_FILTER)
        if (!path) return setNotice('No sound file chosen, so the button was not added.')
        made = { ...made, action: { ...made.action, hash: await importSound(path) } }
      } catch (e) {
        return setNotice(String(e))
      }
    }
    const next = placeNew(newestDeck(), set.id, at, made, wasFree)
    if (typeof next === 'string') return setNotice(next)
    changeDeck(next)
    const missing = firstMissingObsField(made.action) ?? firstMissingTemplateField(made.action)
    // A button that is ready leaves the library open for the next one.
    if (!edit && !missing) return select(null)
    selectSlot(at)
    if (!edit) setFocusField(missing)
  }
  const allow = async (buttonId: string) => {
    setAllowing(true)
    try {
      await editor.allowCommand(buttonId)
    } finally {
      setAllowing(false)
    }
  }

  // ------------------------------------------------------------- the column below the phone

  /** In a narrow window, brings the settings of what was selected into view. */
  const followClick = (e: MouseEvent) => {
    clearTimeout(scrolling.current)
    const { x, y } = pressed.current
    if (e.detail > 1 || (e.detail === 1 && isDrag(e.clientX - x, e.clientY - y))) return
    if (window.matchMedia(BESIDE).matches) return
    if (!(e.target instanceof Element) || !e.target.closest('[aria-pressed], [data-handle]')) return
    scrolling.current = setTimeout(
      () => column.current?.scrollIntoView({ block: 'start', behavior: 'smooth' }),
      SCROLL_MS,
    )
  }

  const shown: PanelPage = page ?? {
    ...{ id: '', name: set!.name, icon: 'grid', enabled: true },
    widgets: [
      { id: 'set', type: 'deck', ...{ x: 0, y: 0, w: 12, h: 6 }, options: { page: set!.id } },
    ],
  }
  const alsoOn = set && grid ? pagesShowing(screen, crumbs[0].id).filter((p) => p !== page) : []

  return (
    <div className="max-w-[1318px] space-y-4">
      <PageTabs
        pages={panel.pages}
        selected={page}
        menu={menu}
        onSelect={(id) => go({ page: id, set: null })}
        onReorder={(from, to) => change({ ...screen, panel: movePage(panel, from, to) })}
        onNew={() => setDialog('new')}
        onSets={() => setDialog('sets')}
      />
      {editor.conflict && (
        <div
          role="alert"
          className="flex flex-wrap items-center gap-3 rounded-lg border border-warn/40 bg-warn/10 p-3 text-warn"
        >
          <span>The buttons were changed elsewhere.</span>
          <Button onClick={editor.load}>Reload</Button>
          <Button onClick={editor.keepMine}>Keep mine</Button>
        </div>
      )}
      <Alert message={editor.saveError} />
      {editor.issues.length > 0 && (
        <div
          role="alert"
          className="rounded-lg border border-danger/50 bg-danger/10 p-3 text-danger"
        >
          <p className="font-medium">Fix these before saving:</p>
          <ul className="mt-1 list-disc pl-5 text-sm">
            {editor.issues.map((issue, n) => (
              <li key={n}>
                {issueText(deck, issue)}
                {issue.pageId && (
                  <button type="button" onClick={() => showIssue(issue)} className="ml-2 underline">
                    Show
                  </button>
                )}
              </li>
            ))}
          </ul>
        </div>
      )}

      <div className="grid items-start gap-4 min-[1100px]:grid-cols-[minmax(0,982px)_20rem]">
        <div
          className="min-w-0"
          onPointerDownCapture={(e) => {
            pressed.current = { x: e.clientX, y: e.clientY }
          }}
          onClick={followClick}
        >
          {!page && set && (
            <div className="mb-3 flex max-w-[982px] flex-wrap items-center gap-3 rounded-lg border border-line bg-card px-4 py-2 text-sm">
              <span className="min-w-0 flex-1">“{crumbs[0].name}” is not on any page.</span>
              <Button
                disabled={panel.pages.length >= MAX_PAGES || !gridSpec}
                onClick={() => {
                  if (!gridSpec) return
                  const next = addPageForSet(screen, crumbs[0].id, gridSpec)
                  change(next.screen)
                  go({ page: next.id, set: null })
                }}
              >
                Add to a new page
              </Button>
              <Button onClick={() => go({ page: panel.pages[0].id, set: null })}>Close</Button>
            </div>
          )}
          <PhoneCanvas
            key={shown.id}
            page={shown}
            specs={specs}
            data={data}
            off={off}
            position={enabledPosition(panel.pages, shown.id)}
            active={active}
            set={set}
            slot={slot}
            cells={{
              onSelect: selectSlot,
              onOpen: (b) => {
                if (b.action.type === 'page' && b.action.target) showSet(b.action.target)
              },
              onBack: () => {
                const up = crumbs.at(-2)
                if (up) go({ ...view, page: page?.id ?? null, set: up.id })
              },
              onMove: moveTo,
              onDropPreset: (at, id) => {
                const preset = presets.find((p) => p.id === id)
                if (preset) void place(buttonFromPreset(preset), at, false)
              },
            }}
            onRemoveButton={deleteButton}
            locked={!page}
            selected={widget?.id ?? null}
            onSelect={(id) => select(id === null ? null : { kind: 'widget', id })}
            onMove={move}
            onResize={resize}
            onRemove={removeOne}
          />
          {set && (
            <div className="mt-3 flex max-w-[982px] flex-wrap items-center gap-x-6 gap-y-2 px-1">
              <nav aria-label="Button set" className="flex min-w-0 items-center gap-2 text-sm">
                {crumbs.map((crumb, at) =>
                  crumb === set ? (
                    <span key={crumb.id} aria-current="true" className="truncate">
                      {crumb.name || crumb.id}
                    </span>
                  ) : (
                    <span key={crumb.id} className="flex items-center gap-2 text-muted">
                      <button
                        type="button"
                        className="underline-offset-2 hover:text-text hover:underline"
                        onClick={() => go({ page: page?.id ?? null, set: crumbs[at].id })}
                      >
                        {crumb.name || crumb.id}
                      </button>
                      ›
                    </span>
                  ),
                )}
              </nav>
              <SetSize
                set={set}
                onChange={(rows, cols) => changeDeck(setGrid(deck, set.id, rows, cols))}
              />
              <span className="text-xs text-muted">
                Hold Ctrl while dragging a button to copy it.
              </span>
            </div>
          )}
        </div>

        <div
          ref={column}
          className="min-w-0 scroll-mt-4 space-y-3 min-[1100px]:sticky min-[1100px]:top-0 min-[1100px]:max-h-[calc(100vh-15.75rem)] min-[1100px]:overflow-y-auto"
        >
          <Alert message={notice} />
          {button && set && slot !== null ? (
            <Inspector
              key={`${set.id}:${button.id}:${focusField ?? ''}`}
              focusField={focusField}
              onAllowCommand={allow}
              saved={savedButtons.has(button.id)}
              busy={allowing}
              button={button}
              deck={deck}
              off={off}
              slot={slot}
              slotCount={set.rows * set.cols}
              reservedSlot0={set.parent !== null}
              onMoveTo={(to, copy) => moveTo(slot, to, copy)}
              onChange={(patch, key) =>
                changeDeck(
                  updateButtonById(newestDeck(), set.id, button.id, patch),
                  key && `${button.id}:${key}`,
                )
              }
              onDelete={() => deleteButton(slot)}
              onClose={() => select(null)}
            />
          ) : widget && spec && page ? (
            <WidgetInspector
              key={widget.id}
              widget={widget}
              spec={spec}
              off={widgetOff(spec, off)}
              onOptions={(patch, typing) =>
                change(
                  {
                    ...screen,
                    panel: {
                      ...panel,
                      pages: panel.pages.map((p) =>
                        p === page ? setOptions(page, widget.id, patch) : p,
                      ),
                    },
                  },
                  typing && `${widget.id}:${typing}`,
                )
              }
              onMove={(x, y) => move(widget.id, x, y)}
              onResize={(w, h) => resize(widget.id, w, h)}
              onDuplicate={() =>
                placeWidget(duplicateWidget(page, widget.id, specs, allIds(panel)), widget.type)
              }
              onRemove={() => removeOne(widget.id)}
              onClose={() => select(null)}
            >
              {widget === grid ? (
                <GridSettings
                  grid={grid}
                  set={crumbs[0]}
                  deck={deck}
                  alsoOn={alsoOn.map((p) => p.name)}
                  onChoose={(id) => {
                    change(chooseSet(screen, page.id, id))
                    setView({ page: page.id, set: null })
                  }}
                  onNew={() => {
                    change(newSetFor(screen, page.id))
                    setView({ page: page.id, set: null })
                  }}
                  onRename={(name) =>
                    changeDeck(renamePage(deck, crumbs[0].id, name), `set:${crumbs[0].id}`)
                  }
                  onSize={(rows, cols) => changeDeck(setGrid(deck, crumbs[0].id, rows, cols))}
                />
              ) : undefined}
            </WidgetInspector>
          ) : (
            <AddPanel
              tab={tab}
              onTab={setTab}
              widgets={page !== null}
              specs={offeredSpecs(specs, off)}
              onWidget={(s) => {
                if (s.type === 'deck') addGridHere()
                else if (page) placeWidget(addWidget(page, s, allIds(panel)), s.type)
              }}
              grid={set !== null}
              slot={empty}
              presets={presets.filter((p) => !buttonOff(p.action, off))}
              onGrid={addGridHere}
              onEmpty={() => void place(EMPTY_BUTTON, null, true)}
              onPreset={(p) => void place(buttonFromPreset(p), null, false)}
            />
          )}
        </div>
      </div>

      {/* A modal of a hidden section would block the whole window. */}
      <TemplateDialog
        open={active && (dialog === 'new' || (dialog === 'replace' && page !== null))}
        title={dialog === 'replace' ? 'Replace with a template' : 'New page'}
        templates={templates}
        data={{ ...data, deck: withSets(deck, templateSets) }}
        blank={dialog !== 'replace'}
        onPick={(template) => {
          if (dialog !== 'replace' || !template || !page) return addNewPage(template)
          const question: Question = {
            title: 'Replace widgets?',
            text: `The widgets on “${page.name}” will be replaced with the ${template.name} template.`,
            action: 'Replace',
            page: page.id,
            apply: (now) => replaceWith(now, page.id, template, templateSets),
          }
          if (page.widgets.length > 0) ask(question)
          else answer(question)
        }}
        onClose={() => setDialog(null)}
      />
      <Dialog
        open={active && dialog === 'rename' && page !== null}
        title="Name and icon"
        onClose={() => setDialog(null)}
      >
        {page && (
          <RenamePage
            page={page}
            onCancel={() => setDialog(null)}
            onDone={(patch) => {
              change(editPage(screen, page.id, patch))
              setDialog(null)
            }}
          />
        )}
      </Dialog>
      <Dialog
        open={active && dialog === 'sets'}
        title="Button sets"
        onClose={() => setDialog(null)}
        footer={<Button onClick={() => setDialog(null)}>Close</Button>}
      >
        <ButtonSets
          screen={screen}
          open={set?.id ?? null}
          onCommit={change}
          onOpen={(id) => {
            showSet(id)
            setTab('buttons')
            setDialog(null)
          }}
        />
      </Dialog>
      <Dialog
        open={active && dialog !== null && typeof dialog === 'object'}
        title={dialog && typeof dialog === 'object' ? dialog.title : ''}
        onClose={() => setDialog(null)}
        footer={
          <>
            <Button onClick={() => setDialog(null)}>Cancel</Button>
            <Button
              variant="danger"
              onClick={() => dialog && typeof dialog === 'object' && answer(dialog)}
            >
              {dialog && typeof dialog === 'object' && dialog.action}
            </Button>
          </>
        }
      >
        <p className="text-sm text-muted">{dialog && typeof dialog === 'object' && dialog.text}</p>
        {orphan && (
          <label className="mt-3 flex items-center gap-2 text-sm">
            <input
              type="checkbox"
              checked={alsoSet}
              onChange={(e) => setAlsoSet(e.target.checked)}
              className="accent-accent"
            />
            Also delete the button set “{orphan.name}”
          </label>
        )}
      </Dialog>
    </div>
  )
}

/** Names the button by what the user sees on it, not by its id. */
function issueText(deck: DeckConfig, { message, buttonId }: DeckIssue): string {
  const label = deck.pages.flatMap((s) => s.buttons).find((b) => b.id === buttonId)?.label
  return label ? message.replace(`button \`${buttonId}\``, `“${label}”`) : message
}

/** The deck with the sets of the templates it lacks, for their previews. */
function withSets(deck: DeckConfig, sets: DeckConfig['pages']): DeckConfig {
  const lacking = sets.filter((s) => !findPage(deck, s.id))
  return { ...deck, pages: [...deck.pages, ...lacking] }
}
