import { listen } from '@tauri-apps/api/event'
import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { History, canonical, classifyRemote, validateDeck, type DeckConfig } from './deck'
import { confirmCommand, getDeck } from './deckApi'
import { getPanel, saveScreen } from './panelApi'
import type { Screen } from './screen'

const same = (a: unknown, b: unknown) => a === b || canonical(a) === canonical(b)

/** The deck with the command of one button as it was confirmed, if it is still that command. */
function withConfirmed(deck: DeckConfig, confirmed: DeckConfig, buttonId: string): DeckConfig {
  const action = confirmed.pages.flatMap((s) => s.buttons).find((b) => b.id === buttonId)?.action
  if (action?.type !== 'command') return deck
  const pages = deck.pages.map((s) => ({
    ...s,
    buttons: s.buttons.map((b) =>
      b.id === buttonId &&
      b.action.type === 'command' &&
      same({ ...b.action, confirmed: null }, { ...action, confirmed: null })
        ? { ...b, action }
        : b,
    ),
  }))
  return { ...deck, pages }
}

/** The draft of what phones show, its history, and how it gets to the agent and back. */
export function useScreen() {
  const [screen, setScreen] = useState<Screen | null>(null)
  const [saved, setSaved] = useState<Screen | null>(null)
  const [loadError, setLoadError] = useState<string | null>(null)
  const [saveError, setSaveError] = useState<string | null>(null)
  const [saving, setSaving] = useState(false)
  /** A save was refused: show what is wrong until it is put right. */
  const [checking, setChecking] = useState(false)
  const [conflict, setConflict] = useState<DeckConfig | null>(null)
  const [history] = useState(() => new History<Screen>())

  // Always the newest, for code that resumes after an await.
  const newest = useRef<Screen | null>(null)
  const stored = useRef<Screen | null>(null)
  // Canonical JSON of the deck of a save in flight: its deck-changed event comes before the answer.
  const pendingDeck = useRef<string | null>(null)
  const lastDeck = useRef<string | null>(null)

  const show = useCallback((next: Screen) => {
    newest.current = next
    setScreen(next)
  }, [])
  const rebase = useCallback((next: Screen) => {
    stored.current = next
    setSaved(next)
  }, [])

  /** Starts over from what is stored. */
  const adopt = useCallback(
    (next: Screen) => {
      history.reset(next)
      show(next)
      rebase(next)
      lastDeck.current = null
      setLoadError(null)
      setSaveError(null)
      setConflict(null)
      setChecking(false)
    },
    [history, show, rebase],
  )
  const load = useCallback(() => {
    Promise.all([getPanel(), getDeck()])
      .then(([panel, deck]) => adopt({ panel, deck }))
      .catch((e: unknown) => {
        newest.current = null
        setScreen(null)
        setLoadError(String(e))
      })
  }, [adopt])
  useEffect(load, [load])

  // The agent changed deck.json: a save of ours, or another writer. Never save in response.
  useEffect(() => {
    let active = true
    let unlisten: (() => void) | undefined
    listen('deck-changed', () => {
      getDeck()
        .then((remote) => {
          if (!active || !stored.current) return
          const action = classifyRemote(
            canonical(remote),
            canonical(stored.current.deck),
            pendingDeck.current,
            !same(newest.current, stored.current),
            lastDeck.current,
          )
          if (action === 'conflict') setConflict(remote)
          else if (action === 'reload') adopt({ ...stored.current, deck: remote })
        })
        .catch((e: unknown) => {
          if (active) setSaveError(`The buttons changed elsewhere and cannot be read: ${String(e)}`)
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

  const dirty = useMemo(() => screen !== null && !same(screen, saved), [screen, saved])
  useEffect(() => {
    if (!dirty) return
    const warn = (e: BeforeUnloadEvent) => e.preventDefault()
    window.addEventListener('beforeunload', warn)
    return () => window.removeEventListener('beforeunload', warn)
  }, [dirty])

  /** Changes with the same `key` in a row are one step to undo. */
  const commit = useCallback(
    (next: Screen, key?: string) => {
      if (next === newest.current) return
      show(next)
      history.push(next, key)
      setSaveError(null)
    },
    [history, show],
  )
  const undo = useCallback(() => {
    const last = history.undo()
    if (last) show(last)
  }, [history, show])
  const redo = useCallback(() => {
    const next = history.redo()
    if (next) show(next)
  }, [history, show])
  const revert = useCallback(() => {
    if (stored.current) commit(stored.current)
  }, [commit])

  /** True when everything is stored. */
  const save = useCallback(async (): Promise<boolean> => {
    const sent = newest.current
    if (!sent || pendingDeck.current !== null) return false
    if (conflict) {
      setSaveError('The buttons were changed elsewhere. Choose Reload or Keep mine first.')
      return false
    }
    setSaveError(null)
    const refused = validateDeck(sent.deck).length > 0
    setChecking(refused)
    if (refused) return false
    const deck = canonical(sent.deck)
    pendingDeck.current = deck
    setSaving(true)
    try {
      const answer = await saveScreen(sent)
      lastDeck.current = deck
      rebase(answer)
      // The agent fills in the options a new widget left out. Edits made meanwhile stay.
      if (newest.current === sent) {
        history.replaceTop(answer)
        show(answer)
      }
      setConflict(null)
      return true
    } catch (e) {
      setSaveError(String(e))
      // The buttons may be stored even so: then they are not a change from elsewhere.
      const now = await getDeck().catch(() => null)
      if (now && canonical(now) === deck && stored.current) {
        lastDeck.current = deck
        rebase({ ...stored.current, deck: now })
      }
      return false
    } finally {
      pendingDeck.current = null
      setSaving(false)
    }
  }, [history, show, rebase, conflict])

  /** Saves first, then lets a button run its command from phones. Rejects with a message. */
  const allowCommand = useCallback(
    async (buttonId: string) => {
      if (!same(newest.current, stored.current) && !(await save()))
        throw new Error('Fix the problems above the phone and save, then allow the command.')
      const deck = await confirmCommand(buttonId)
      lastDeck.current = canonical(deck)
      if (stored.current) rebase({ ...stored.current, deck })
      if (newest.current)
        commit({
          ...newest.current,
          deck: withConfirmed(newest.current.deck, deck, buttonId),
        })
      setConflict(null)
    },
    [save, rebase, commit],
  )

  const issues = useMemo(
    () => (checking && screen ? validateDeck(screen.deck) : []),
    [checking, screen],
  )
  return {
    screen,
    saved,
    dirty,
    saving,
    loadError,
    saveError,
    issues,
    conflict: conflict !== null,
    canUndo: history.canUndo,
    canRedo: history.canRedo,
    newest,
    load,
    commit,
    undo,
    redo,
    revert,
    save,
    allowCommand,
    /** The draft stays, and is compared with what the other writer stored. */
    keepMine: () => {
      if (conflict && stored.current) rebase({ ...stored.current, deck: conflict })
      setConflict(null)
      setSaveError(null)
    },
  }
}
