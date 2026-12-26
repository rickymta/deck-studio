import { useCallback, useEffect, useState } from 'react'
import { canonical, deckPageOf, type DeckTarget } from '../../lib/deck'
import type { SectionActions } from '../../lib/dirty'
import {
  LAST_SHOWN,
  addRefusal,
  blankPage,
  duplicatePage,
  enabledPosition,
  isLastShown,
  movePage,
  replaceWidgets,
  setOptions,
} from '../../lib/pagesEdit'
import {
  addWidget,
  allIds,
  duplicateWidget,
  moveWidget,
  pageFromTemplate,
  removeWidget,
  resizeWidget,
  type PageTemplate,
  type PanelConfig,
  type PanelPage,
  type WidgetSpec,
} from '../../lib/panel'
import { getPanel, panelTemplates, savePanel, widgetCatalog } from '../../lib/panelApi'
import { offeredSpecs, widgetOff, type OffPlugins } from '../../lib/plugins'
import { usePreviewData } from '../../lib/usePreviewData'
import Alert from '../Alert'
import Button from '../ui/Button'
import Card from '../ui/Card'
import Dialog from '../ui/Dialog'
import PageHeader from './PageHeader'
import PageList from './PageList'
import PhoneCanvas from './PhoneCanvas'
import TemplateDialog from './TemplateDialog'
import WidgetCatalog from './WidgetCatalog'
import WidgetInspector from './WidgetInspector'

type OpenDialog = 'new' | 'replace' | 'clear' | 'delete' | { replaceWith: PageTemplate }

/** Why the last click did nothing, shown in the card that was clicked. */
interface Notice {
  at: 'page' | 'catalog' | 'widget'
  text: string
}

interface Props {
  active: boolean
  /** Parts of the app that are off, whose widgets phones do not get. */
  off: OffPlugins
  onActions: (actions: SectionActions) => void
  /** Opens the button editor. */
  onEditButtons: (target: DeckTarget) => void
}

/** The page editor: works on a copy of the panel until it is saved. */
export default function PagesSection({ active, off, onActions, onEditButtons }: Props) {
  const [specs, setSpecs] = useState<WidgetSpec[]>([])
  const [templates, setTemplates] = useState<PageTemplate[]>([])
  const [saved, setSaved] = useState<PanelConfig | null>(null)
  const [draft, setDraft] = useState<PanelConfig | null>(null)
  const [loadError, setLoadError] = useState<string | null>(null)
  const [saveError, setSaveError] = useState<string | null>(null)
  const [saving, setSaving] = useState(false)
  const [notice, setNotice] = useState<Notice | null>(null)
  const [pageId, setPageId] = useState<string | null>(null)
  const [widgetId, setWidgetId] = useState<string | null>(null)
  const [dialog, setDialog] = useState<OpenDialog | null>(null)
  const data = { ...usePreviewData(active), off }

  const load = useCallback(() => {
    Promise.all([getPanel(), widgetCatalog(), panelTemplates()])
      .then(([panel, catalog, pages]) => {
        setSaved(panel)
        setDraft(panel)
        setSpecs(catalog)
        setTemplates(pages)
        setLoadError(null)
      })
      .catch((e: unknown) => setLoadError(String(e)))
  }, [])
  useEffect(load, [load])

  const dirty = draft !== saved && canonical(draft) !== canonical(saved)

  const save = useCallback(() => {
    if (!draft) return
    setSaving(true)
    setSaveError(null)
    savePanel(draft)
      .then(() =>
        // The agent fills in the options a new widget left out.
        getPanel().catch((e: unknown) => {
          console.error('cannot read back the saved pages', e)
          return draft
        }),
      )
      .then((stored) => {
        setSaved(stored)
        // Edits made while saving stay, as unsaved changes.
        setDraft((current) => (current === draft ? stored : current))
      })
      .catch((e: unknown) => setSaveError(String(e)))
      .finally(() => setSaving(false))
  }, [draft])

  const revert = useCallback(() => {
    setDraft(saved)
    setSaveError(null)
    setNotice(null)
  }, [saved])

  useEffect(() => {
    onActions({ dirty, save, revert, saving })
  }, [onActions, dirty, save, revert, saving])

  useEffect(() => {
    if (!dirty) return
    const warn = (e: BeforeUnloadEvent) => e.preventDefault()
    window.addEventListener('beforeunload', warn)
    return () => window.removeEventListener('beforeunload', warn)
  }, [dirty])

  if (loadError) {
    return (
      <div>
        <Alert message={loadError} />
        <Button onClick={load} className="mt-3">
          Retry
        </Button>
      </div>
    )
  }
  if (!draft) return <p className="text-sm text-muted">Loading…</p>

  const index = Math.max(
    0,
    draft.pages.findIndex((p) => p.id === pageId),
  )
  const page = draft.pages[index]
  const widget = page.widgets.find((w) => w.id === widgetId)
  const grid = page.widgets.find((w) => w.type === 'deck')
  const spec = specs.find((s) => s.type === widget?.type)
  const noticeAt = (at: Notice['at']) => (notice?.at === at ? notice.text : null)

  const commit = (next: PanelConfig) => {
    setDraft(next)
    setSaveError(null)
    setNotice(null)
  }
  const editPage = (next: PanelPage) => {
    // A refused edit returns the same page.
    if (next === page) return
    commit({ ...draft, pages: draft.pages.map((p) => (p === page ? next : p)) })
  }
  const selectPage = (id: string) => {
    setPageId(id)
    setWidgetId(null)
    setNotice(null)
  }
  const selectWidget = (id: string | null) => {
    setWidgetId(id)
    setNotice(null)
  }
  const move = (id: string, x: number, y: number) => editPage(moveWidget(page, id, x, y, specs))
  const resize = (id: string, w: number, h: number) => editPage(resizeWidget(page, id, w, h, specs))
  const editButtons = (id: string, slot: number | null) => {
    const option = page.widgets.find((w) => w.id === id)?.options.page
    const target = data.deck && deckPageOf(data.deck, typeof option === 'string' ? option : '')
    if (target) onEditButtons({ pageId: target.id, slot })
  }
  const remove = (id: string) => {
    editPage(removeWidget(page, id))
    setWidgetId(null)
  }
  /** Shows a page with one more widget and selects it, or says why there is none. */
  const place = (next: PanelPage | null, type: WidgetSpec['type'], at: Notice['at']) => {
    if (!next) {
      setNotice({ at, text: addRefusal(page, type) })
      return
    }
    editPage(next)
    setWidgetId(next.widgets.at(-1)!.id)
  }

  const addPage = (template: PageTemplate | null) => {
    const taken = allIds(draft)
    const next = template ? pageFromTemplate(template, taken) : blankPage(taken)
    commit({ ...draft, pages: [...draft.pages, next] })
    selectPage(next.id)
    setDialog(null)
  }
  const replaceWith = (template: PageTemplate) => {
    editPage(replaceWidgets(page, template, allIds(draft)))
    setWidgetId(null)
    setDialog(null)
  }
  const copyPage = () => {
    const next = duplicatePage(draft, page.id)
    commit(next)
    selectPage(next.pages[index + 1].id)
  }
  const clearPage = () => {
    editPage({ ...page, widgets: [] })
    setWidgetId(null)
    setDialog(null)
  }
  const deletePage = () => {
    const pages = draft.pages.filter((p) => p !== page)
    commit({ ...draft, pages })
    selectPage(pages[Math.min(index, pages.length - 1)].id)
    setDialog(null)
  }
  const refuseLastShown = () => setNotice({ at: 'page', text: LAST_SHOWN })

  const confirm =
    dialog === 'delete'
      ? {
          title: 'Delete page?',
          text: `“${page.name}” and its widgets will be removed.`,
          action: 'Delete page',
          run: deletePage,
        }
      : dialog === 'clear'
        ? {
            title: 'Clear page?',
            text: `All widgets on “${page.name}” will be removed.`,
            action: 'Clear page',
            run: clearPage,
          }
        : dialog !== null && typeof dialog === 'object'
          ? {
              title: 'Replace widgets?',
              text: `The widgets on “${page.name}” will be replaced with the ${dialog.replaceWith.name} template.`,
              action: 'Replace',
              run: () => replaceWith(dialog.replaceWith),
            }
          : null

  return (
    <div className="grid gap-4 lg:grid-cols-[15rem_minmax(0,1fr)]">
      <PageList
        pages={draft.pages}
        selected={page.id}
        onSelect={selectPage}
        onReorder={(from, to) => commit(movePage(draft, from, to))}
        onNew={() => setDialog('new')}
      />
      {/* The inspector sits beside the catalog, or beside the phone where there is room. */}
      <div className="grid items-start gap-4 lg:grid-cols-[minmax(0,1fr)_20rem] min-[102.5rem]:grid-cols-[minmax(0,982px)_20rem] min-[102.5rem]:grid-rows-[auto_1fr]">
        <div className="min-w-0 space-y-4 lg:col-span-2 lg:col-start-1 lg:row-start-1 min-[102.5rem]:col-span-1">
          <PageHeader
            page={page}
            index={index}
            count={draft.pages.length}
            notice={noticeAt('page')}
            onChange={(patch) => editPage({ ...page, ...patch })}
            onShown={(enabled) => {
              if (!enabled && isLastShown(draft, page.id)) refuseLastShown()
              else editPage({ ...page, enabled })
            }}
            onMove={(to) => commit(movePage(draft, index, to))}
            onReplace={() => setDialog('replace')}
            onDuplicate={copyPage}
            onClear={() => setDialog('clear')}
            onDelete={() => {
              if (isLastShown(draft, page.id)) refuseLastShown()
              else setDialog('delete')
            }}
            onEditButtons={grid ? () => editButtons(grid.id, null) : null}
          />
          <Alert message={saveError} />
          <PhoneCanvas
            key={page.id}
            page={page}
            specs={specs}
            data={data}
            off={off}
            position={enabledPosition(draft.pages, page.id)}
            active={active}
            selected={widget?.id ?? null}
            onSelect={selectWidget}
            onMove={move}
            onResize={resize}
            onRemove={remove}
            onEditButtons={editButtons}
          />
        </div>
        <div className="lg:col-start-2 lg:row-start-2 min-[102.5rem]:row-span-2 min-[102.5rem]:row-start-1">
          {widget && spec ? (
            <WidgetInspector
              key={widget.id}
              widget={widget}
              spec={spec}
              notice={noticeAt('widget')}
              off={widgetOff(spec, off)}
              deck={data.deck}
              onEditButtons={() => editButtons(widget.id, null)}
              onOptions={(patch) => editPage(setOptions(page, widget.id, patch))}
              onMove={(x, y) => move(widget.id, x, y)}
              onResize={(w, h) => resize(widget.id, w, h)}
              onDuplicate={() =>
                place(duplicateWidget(page, widget.id, specs, allIds(draft)), widget.type, 'widget')
              }
              onRemove={() => remove(widget.id)}
            />
          ) : (
            <Card title="Widget">
              <p className="text-sm text-muted">
                Select a widget on the phone to change it. Drag it to move it, or drag its corner to
                resize it.
              </p>
              {grid && (
                <p className="mt-2 text-sm">Double-click a button on the phone to edit it.</p>
              )}
            </Card>
          )}
        </div>
        <div className="min-w-0 lg:col-start-1 lg:row-start-2">
          <WidgetCatalog
            specs={offeredSpecs(specs, off)}
            notice={noticeAt('catalog')}
            onAdd={(s) => place(addWidget(page, s, allIds(draft)), s.type, 'catalog')}
          />
        </div>
      </div>

      <TemplateDialog
        open={active && (dialog === 'new' || dialog === 'replace')}
        title={dialog === 'replace' ? 'Replace with a template' : 'New page'}
        templates={templates}
        data={data}
        blank={dialog !== 'replace'}
        onPick={(template) => {
          if (dialog !== 'replace' || !template) addPage(template)
          else if (page.widgets.length > 0) setDialog({ replaceWith: template })
          else replaceWith(template)
        }}
        onClose={() => setDialog(null)}
      />
      <Dialog
        // A modal of a hidden section would block the whole window.
        open={active && confirm !== null}
        title={confirm?.title ?? ''}
        onClose={() => setDialog(null)}
        footer={
          <>
            <Button onClick={() => setDialog(null)}>Cancel</Button>
            <Button variant="danger" onClick={confirm?.run}>
              {confirm?.action}
            </Button>
          </>
        }
      >
        <p className="text-sm text-muted">{confirm?.text}</p>
      </Dialog>
    </div>
  )
}
