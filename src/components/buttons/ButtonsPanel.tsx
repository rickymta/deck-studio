import { listen } from '@tauri-apps/api/event'
import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import {
  History,
  addPage,
  buttonFromPreset,
  firstMissingObsField,
  firstMissingTemplateField,
  type FocusField,
  canonical,
  copyButton,
  deletePage,
  findPage,
  isIssue,
  moveButton,
  placeButton,
  removeButton,
  renamePage,
  reparentPage,
  setGrid,
  setHome,
  classifyRemote,
  updateButtonById,
  validateDeck,
  type ButtonDef,
  type DeckConfig,
  type DeckIssue,
  type Preset,
} from '../../lib/deck'
import {
  SOUND_FILTER,
  confirmCommand,
  getDeck,
  importSound,
  listPresets,
  pickFile,
  saveDeck,
} from '../../lib/deckApi'
import Alert from '../Alert'
import AudioStatus from './AudioStatus'
import GridEditor from './GridEditor'
import Inspector from './Inspector'
import ObsSettings from './ObsSettings'
import PageTree from './PageTree'
import PresetLibrary from './PresetLibrary'

export default function ButtonsPanel({
  onDirtyChange,
}: {
  onDirtyChange?: (dirty: boolean) => void
}) {
  const [deck, setDeck] = useState<DeckConfig | null>(null)
  const [baseline, setBaseline] = useState('')
  const [loadError, setLoadError] = useState<string | null>(null)
  const [saveError, setSaveError] = useState<string | null>(null)
  const [notice, setNotice] = useState<string | null>(null)
  const [issues, setIssues] = useState<DeckIssue[] | null>(null)
  const [conflict, setConflict] = useState<DeckConfig | null>(null)
  const [saving, setSaving] = useState(false)
  const [allowing, setAllowing] = useState(false)
  const [presets, setPresets] = useState<Preset[]>([])
  const [pageId, setPageId] = useState('')
  const [slot, setSlotRaw] = useState<number | null>(null)
  const [focusField, setFocusField] = useState<FocusField | null>(null)
  // Any selection change drops a pending "focus the scene/source field" request.
  const setSlot = useCallback((v: number | null | ((p: number | null) => number | null)) => {
    setSlotRaw(v)
    setFocusField(null)
  }, [])
  const [, bump] = useState(0)
  const [history] = useState(() => new History())

  const dirty = deck !== null && canonical(deck) !== baseline
  const savedIds = useMemo(() => {
    try {
      const d = JSON.parse(baseline) as DeckConfig
      return new Set(d.pages.flatMap((p) => p.buttons.map((b) => b.id)))
    } catch {
      return new Set<string>()
    }
  }, [baseline])
  const latest = useRef({ baseline, dirty })
  useEffect(() => {
    latest.current = { baseline, dirty }
  })
  // Always the newest deck, for code that resumes after an await.
  const deckRef = useRef<DeckConfig | null>(null)
  const pageRef = useRef('')
  useEffect(() => {
    pageRef.current = pageId
  })
  // Canonical JSON of a save in flight: its deck-changed event arrives before save_deck returns.
  const pendingSave = useRef<string | null>(null)
  // Canonical JSON of the last deck we saved successfully (survives until the next save).
  const lastSaved = useRef<string | null>(null)
  useEffect(() => {
    onDirtyChange?.(dirty)
  }, [dirty, onDirtyChange])

  const adopt = useCallback(
    (d: DeckConfig) => {
      deckRef.current = d
      setDeck(d)
      setBaseline(canonical(d))
      history.reset(d)
      setLoadError(null)
      setConflict(null)
      setSaveError(null)
      setIssues(null)
      lastSaved.current = null
      setPageId((cur) => (d.pages.some((p) => p.id === cur) ? cur : d.home))
      setSlot(null)
      bump((n) => n + 1)
    },
    [history, setSlot],
  )

  const load = useCallback(() => {
    getDeck()
      .then(adopt)
      .catch((e: unknown) => {
        setDeck(null)
        setLoadError(String(e))
      })
  }, [adopt])

  useEffect(() => {
    load()
    listPresets()
      .then(setPresets)
      .catch((e: unknown) => setNotice(`Cannot load presets: ${String(e)}`))
  }, [load])

  // The agent changed deck.json (a save of ours, or another writer). Never save in response.
  useEffect(() => {
    let active = true
    let unlisten: (() => void) | undefined
    listen('deck-changed', () => {
      getDeck()
        .then((remote) => {
          if (!active) return
          const action = classifyRemote(
            canonical(remote),
            latest.current.baseline,
            pendingSave.current,
            latest.current.dirty,
            lastSaved.current,
          )
          if (action === 'conflict') setConflict(remote)
          else if (action === 'reload') adopt(remote)
        })
        .catch((e: unknown) => {
          if (!active) return
          if (latest.current.dirty)
            setSaveError(`Deck changed elsewhere and cannot be read: ${String(e)}`)
          else {
            setDeck(null)
            setLoadError(String(e))
          }
        })
    })
      .then((fn) => {
        if (active) unlisten = fn
        else fn()
      })
      .catch((e: unknown) => console.error('deck-changed listener failed', e))
    return () => {
      active = false
      unlisten?.()
    }
  }, [adopt])

  useEffect(() => {
    if (!dirty) return
    const warn = (e: BeforeUnloadEvent) => e.preventDefault()
    window.addEventListener('beforeunload', warn)
    return () => window.removeEventListener('beforeunload', warn)
  }, [dirty])

  const liveIssues = useMemo(() => (issues && deck ? validateDeck(deck) : null), [issues, deck])
  const shownIssues = liveIssues && liveIssues.length > 0 ? liveIssues : null

  if (loadError) {
    return (
      <div className="mt-6">
        <div role="alert" className="rounded-lg border border-red-500 bg-red-950 p-4 text-red-200">
          <p className="font-medium">The button deck cannot be loaded.</p>
          <p className="mt-1 break-words font-mono text-sm">{loadError}</p>
        </div>
        <button
          type="button"
          onClick={load}
          className="mt-3 rounded bg-zinc-700 px-3 py-1 text-sm hover:bg-zinc-600"
        >
          Retry
        </button>
      </div>
    )
  }
  if (!deck) return <p className="mt-6 text-zinc-400">Loading…</p>

  const page = findPage(deck, pageId) ?? findPage(deck, deck.home)!
  const selected: ButtonDef | null =
    slot === null ? null : (page.buttons.find((b) => b.slot === slot) ?? null)

  const commit = (next: DeckConfig, key?: string) => {
    if (next === deckRef.current) return
    deckRef.current = next
    setDeck(next)
    history.push(next, key)
    setSaveError(null)
    setNotice(null)
    bump((n) => n + 1)
  }
  const apply = (r: DeckConfig | DeckIssue, key?: string) => {
    if (isIssue(r)) {
      setNotice(r.message)
      return false
    }
    commit(r, key)
    return true
  }

  const undo = () => {
    const d = history.undo()
    if (d) {
      deckRef.current = d
      setDeck(d)
      bump((n) => n + 1)
    }
  }
  const redo = () => {
    const d = history.redo()
    if (d) {
      deckRef.current = d
      setDeck(d)
      bump((n) => n + 1)
    }
  }

  const firstEmpty = () => {
    const used = new Set(page.buttons.map((b) => b.slot))
    for (let s = page.parent !== null ? 1 : 0; s < page.rows * page.cols; s++)
      if (!used.has(s)) return s
    return null
  }

  const placePreset = async (preset: Preset, target: number | null) => {
    const pid = page.id
    let at = target
    if (at === null && slot !== null && !(page.parent !== null && slot === 0)) at = slot
    at ??= firstEmpty()
    if (at === null) {
      setNotice('This page has no empty slot. Select a slot to replace it, or enlarge the grid.')
      return
    }
    const wasFree = !page.buttons.some((b) => b.slot === at)
    let button = buttonFromPreset(preset)
    if (button.action.type === 'sound' && button.action.hash === '') {
      try {
        const path = await pickFile(SOUND_FILTER)
        if (!path) {
          setNotice('No sound file chosen, so the “Play sound” button was not placed.')
          return
        }
        button = { ...button, action: { ...button.action, hash: await importSound(path) } }
      } catch (e) {
        setNotice(String(e))
        return
      }
    }
    // Resume from the newest deck: the user may have kept editing while the picker was open.
    const base = cur()
    const dest = findPage(base, pid)
    if (!dest) {
      setNotice('The page was deleted while you chose the file, so the button was not placed.')
      return
    }
    if (at >= dest.rows * dest.cols) {
      setNotice('That slot no longer exists (the grid was resized), so the button was not placed.')
      return
    }
    if (wasFree && dest.buttons.some((b) => b.slot === at)) {
      setNotice(
        'That slot is now taken, so the button was not placed. Pick another slot and try again.',
      )
      return
    }
    const next = placeButton(base, pid, at, button)
    if (next === base)
      setNotice('That slot cannot hold a button (slot 0 of a folder is reserved for Back).')
    else {
      commit(next)
      if (pageRef.current === pid) {
        setSlot(at)
        // Templates (obs-scene, …) arrive with an empty field: send the user straight to it.
        setFocusField(
          firstMissingObsField(button.action) ?? firstMissingTemplateField(button.action),
        )
      }
    }
  }

  const save = (): Promise<boolean> => {
    const found = validateDeck(deck)
    setIssues(found)
    if (found.length > 0) {
      setSaveError(null)
      return Promise.resolve(false)
    }
    setSaving(true)
    setSaveError(null)
    const sent = canonical(deck)
    pendingSave.current = sent
    return saveDeck(deck)
      .then(() => {
        // Synchronously, before the passive effects: a late deck-changed read must see this.
        lastSaved.current = sent
        const now = deckRef.current
        latest.current = { baseline: sent, dirty: now !== null && canonical(now) !== sent }
        setBaseline(sent)
        setConflict((c) => (c && canonical(c) === sent ? null : c))
        return true
      })
      .catch((e: unknown) => {
        setSaveError(String(e))
        return false
      })
      .finally(() => {
        pendingSave.current = null
        setSaving(false)
      })
  }

  // Saves pending edits, then lets the backend confirm the command and adopts the stored deck.
  const allowCommand = async (buttonId: string) => {
    setAllowing(true)
    try {
      if (dirty && !(await save())) {
        throw new Error('Fix the problems above and save, then allow the command.')
      }
      const next = await confirmCommand(buttonId)
      // Same deck plus the new `confirmed`: keep selection and undo history.
      const sent = canonical(next)
      deckRef.current = next
      setDeck(next)
      setBaseline(sent)
      latest.current = { baseline: sent, dirty: false }
      history.push(next)
      lastSaved.current = sent
      setConflict(null)
      setSaveError(null)
      bump((n) => n + 1)
    } finally {
      setAllowing(false)
    }
  }

  const cur = () => deckRef.current ?? deck
  const moveTo = (from: number, to: number, copy: boolean) => {
    const base = cur()
    const next = copy ? copyButton(base, page.id, from, to) : moveButton(base, page.id, from, to)
    if (next === base) {
      setNotice('That button cannot go there.')
      return
    }
    commit(next)
    setSlot(to)
  }

  const jumpTo = (i: DeckIssue) => {
    if (i.pageId && findPage(deck, i.pageId)) {
      setPageId(i.pageId)
      const b = findPage(deck, i.pageId)?.buttons.find((x) => x.id === i.buttonId)
      setSlot(b ? b.slot : null)
    }
  }

  const btn =
    'rounded bg-zinc-700 px-3 py-1 text-sm hover:bg-zinc-600 disabled:opacity-40 disabled:hover:bg-zinc-700'
  return (
    <div className="mt-4">
      <div className="mb-3 space-y-2">
        <ObsSettings />
        <AudioStatus />
      </div>
      <div className="flex flex-wrap items-center gap-2">
        <button type="button" onClick={undo} disabled={!history.canUndo} className={btn}>
          Undo
        </button>
        <button type="button" onClick={redo} disabled={!history.canRedo} className={btn}>
          Redo
        </button>
        <button
          type="button"
          onClick={() => void save()}
          disabled={saving || !dirty}
          className="rounded bg-sky-700 px-4 py-1 text-sm font-medium hover:bg-sky-600 disabled:opacity-40 disabled:hover:bg-sky-700"
        >
          {saving ? 'Saving…' : 'Save'}
        </button>
        {dirty ? (
          <span role="status" className="text-sm text-amber-300">
            Unsaved changes — the phone is not updated until you save.
          </span>
        ) : (
          <span className="text-sm text-zinc-500">All changes saved.</span>
        )}
      </div>

      {conflict && (
        <div
          role="alert"
          className="mt-3 flex flex-wrap items-center gap-3 rounded-lg border border-amber-500 bg-amber-950 p-3 text-amber-200"
        >
          <span>Deck changed elsewhere.</span>
          <button
            type="button"
            onClick={() => adopt(conflict)}
            className="rounded bg-amber-700 px-3 py-1 text-sm text-white hover:bg-amber-600"
          >
            Reload
          </button>
          <button
            type="button"
            onClick={() => setConflict(null)}
            className="rounded bg-zinc-700 px-3 py-1 text-sm text-white hover:bg-zinc-600"
          >
            Keep mine
          </button>
        </div>
      )}
      <Alert message={saveError} />
      <Alert message={notice} />
      {shownIssues && (
        <div
          role="alert"
          className="mt-2 rounded-lg border border-red-500 bg-red-950 p-3 text-red-200"
        >
          <p className="font-medium">Fix these before saving:</p>
          <ul className="mt-1 list-disc pl-5 text-sm">
            {shownIssues.map((i, n) => (
              <li key={n}>
                {i.message}
                {i.pageId && (
                  <button type="button" onClick={() => jumpTo(i)} className="ml-2 underline">
                    Show
                  </button>
                )}
              </li>
            ))}
          </ul>
        </div>
      )}

      <div className="mt-4 grid gap-4 lg:grid-cols-[14rem_minmax(0,1fr)_20rem]">
        <PageTree
          deck={deck}
          selected={page.id}
          onSelect={(id) => {
            setPageId(id)
            setSlot(null)
          }}
          onAdd={(parent) => {
            const { deck: next, id } = addPage(
              cur(),
              parent,
              parent === null ? 'New page' : 'New folder',
            )
            commit(next)
            setPageId(id)
            setSlot(null)
          }}
          onRename={(id, name) => commit(renamePage(cur(), id, name), `rename:${id}`)}
          onDelete={(id) => {
            const r = deletePage(cur(), id)
            apply(r)
            if (!isIssue(r) && !r.pages.some((p) => p.id === pageId)) {
              setPageId(r.home)
              setSlot(null)
            }
          }}
          onSetHome={(id) => apply(setHome(cur(), id))}
          onReparent={(id, parent) => apply(reparentPage(cur(), id, parent))}
        />
        <GridEditor
          page={page}
          selectedSlot={slot}
          onSelect={setSlot}
          onMove={(from, to, copy) => {
            moveTo(from, to, copy)
          }}
          onDropPreset={(s, id) => {
            const p = presets.find((x) => x.id === id)
            if (p) void placePreset(p, s)
          }}
          onDelete={(s) => {
            commit(removeButton(cur(), page.id, s))
            setSlot((prev) => (prev === s ? null : prev))
          }}
          onGrid={(rows, cols) => apply(setGrid(cur(), page.id, rows, cols))}
        />
        <Inspector
          key={`${page.id}:${selected?.id ?? ''}:${focusField ?? ''}`}
          focusField={focusField}
          onAllowCommand={allowCommand}
          saved={selected !== null && savedIds.has(selected.id)}
          busy={allowing || saving}
          button={selected}
          deck={deck}
          slotCount={page.rows * page.cols}
          reservedSlot0={page.parent !== null}
          slot={slot}
          onMoveTo={(to, copy) => slot !== null && moveTo(slot, to, copy)}
          onChange={(patch, key) => {
            const bid = selected?.id
            const base = cur()
            if (bid) commit(updateButtonById(base, page.id, bid, patch), key && `${bid}:${key}`)
          }}
          onDelete={() => {
            if (slot !== null) commit(removeButton(cur(), page.id, slot))
            setSlot(null)
          }}
        />
      </div>
      <div className="mt-4">
        <PresetLibrary presets={presets} onPlace={(p) => void placePreset(p, null)} />
      </div>
    </div>
  )
}
