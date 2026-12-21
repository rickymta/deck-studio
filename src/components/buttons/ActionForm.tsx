import { useEffect, useRef, useState } from 'react'
import {
  ACTION_TYPES,
  defaultAction,
  type ActionDef,
  type DeckConfig,
  type MediaKey,
} from '../../lib/deck'
import { SOUND_FILTER, importSound, isMac, pickFile, runAction } from '../../lib/deckApi'
import Alert from '../Alert'
import HotkeyRecorder from './HotkeyRecorder'

const MEDIA: { key: MediaKey; label: string }[] = [
  { key: 'playPause', label: 'Play / pause' },
  { key: 'next', label: 'Next track' },
  { key: 'prev', label: 'Previous track' },
  { key: 'mute', label: 'Mute' },
  { key: 'volUp', label: 'Volume up' },
  { key: 'volDown', label: 'Volume down' },
]

const field = 'w-full rounded border border-zinc-700 bg-zinc-800 px-2 py-1 text-sm'
const COUNTDOWN_S = 2

/** Run: hotkeys fire into the focused window (DeckStudio itself), so they wait 2 s, cancelable. */
function RunButton({ action }: { action: ActionDef }) {
  const [count, setCount] = useState<number | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [done, setDone] = useState(false)
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined)

  useEffect(() => () => clearTimeout(timer.current), [])
  useEffect(() => {
    clearTimeout(timer.current)
    setCount(null) // eslint-disable-line react-hooks/set-state-in-effect -- reset when the action changes
    setDone(false)
    setError(null)
  }, [action])

  const fire = () => {
    setCount(null)
    runAction(action)
      .then(() => setDone(true))
      .catch((e: unknown) => setError(String(e)))
  }
  const tick = (left: number) => {
    setCount(left)
    timer.current = setTimeout(() => (left <= 1 ? fire() : tick(left - 1)), 1000)
  }
  const start = () => {
    setError(null)
    setDone(false)
    if (action.type === 'hotkey') tick(COUNTDOWN_S)
    else fire()
  }
  const cancel = () => {
    clearTimeout(timer.current)
    setCount(null)
  }

  return (
    <div>
      {count === null ? (
        <button
          type="button"
          onClick={start}
          className="rounded bg-emerald-700 px-3 py-1 text-sm hover:bg-emerald-600"
        >
          Run
        </button>
      ) : (
        <button
          type="button"
          onClick={cancel}
          className="rounded bg-red-700 px-3 py-1 text-sm hover:bg-red-600"
        >
          Cancel ({count})
        </button>
      )}
      {action.type === 'hotkey' && (
        <p role="status" className="mt-1 text-xs text-amber-300">
          {count === null
            ? `Run presses the keys into the focused window, which is DeckStudio itself. It waits ${COUNTDOWN_S} s so you can switch windows first.`
            : `Switch to the target window now… firing in ${count} s.`}
        </p>
      )}
      {done && count === null && (
        <p role="status" className="mt-1 text-xs text-emerald-400">
          Done.
        </p>
      )}
      <Alert message={error} />
    </div>
  )
}

export default function ActionForm({
  action,
  deck,
  onChange,
  onPatchAction,
}: {
  action: ActionDef
  deck: DeckConfig
  /** Applies to the newest action of this button, for results that arrive after an await. */
  onPatchAction: (f: (a: ActionDef) => ActionDef) => void
  onChange: (a: ActionDef, coalesce?: string) => void
}) {
  const [error, setError] = useState<string | null>(null)
  const [argsText, setArgsText] = useState(action.type === 'launch' ? action.args.join('\n') : '')
  // Undo/redo (or any outside change) can alter the args: resync unless the text already parses to them.
  const outsideArgs = action.type === 'launch' ? action.args.join('\n') : ''
  if (
    outsideArgs !==
    argsText
      .split('\n')
      .filter((l) => l.trim() !== '')
      .join('\n')
  ) {
    setArgsText(outsideArgs)
  }

  const chooseSound = async () => {
    setError(null)
    try {
      const path = await pickFile(SOUND_FILTER)
      if (!path) return
      const hash = await importSound(path)
      onPatchAction((a) => (a.type === 'sound' ? { ...a, hash } : a))
    } catch (e) {
      setError(String(e))
    }
  }
  const chooseLaunch = async () => {
    setError(null)
    try {
      const path = await pickFile()
      if (path) onPatchAction((a) => (a.type === 'launch' ? { ...a, target: path } : a))
    } catch (e) {
      setError(String(e))
    }
  }

  return (
    <fieldset>
      <legend className="text-xs uppercase tracking-wide text-zinc-400">Action</legend>
      <select
        aria-label="Action type"
        value={action.type}
        onChange={(e) => onChange(defaultAction(e.target.value as ActionDef['type'], deck))}
        className={`mt-1 ${field}`}
      >
        {ACTION_TYPES.map((t) => (
          <option key={t.type} value={t.type}>
            {t.label}
          </option>
        ))}
      </select>
      <div className="mt-2 space-y-2">
        {action.type === 'hotkey' && (
          <HotkeyRecorder
            value={action.chord}
            onChange={(chord) => onChange({ ...action, chord }, 'chord')}
          />
        )}
        {action.type === 'text' && (
          <textarea
            aria-label="Text to type"
            rows={3}
            value={action.text}
            onChange={(e) => onChange({ ...action, text: e.target.value }, 'text')}
            className={field}
          />
        )}
        {action.type === 'launch' && (
          <>
            <div className="flex gap-2">
              <input
                aria-label="Launch target"
                value={action.target}
                placeholder="Program or file path"
                onChange={(e) => onChange({ ...action, target: e.target.value }, 'target')}
                className={`min-w-0 flex-1 ${field}`}
              />
              <button
                type="button"
                onClick={() => void chooseLaunch()}
                className="rounded bg-zinc-700 px-3 py-1 text-sm hover:bg-zinc-600"
              >
                Browse…
              </button>
            </div>
            <textarea
              aria-label="Arguments (one per line)"
              rows={2}
              value={argsText}
              placeholder="Arguments, one per line"
              onChange={(e) => {
                setArgsText(e.target.value)
                onChange(
                  { ...action, args: e.target.value.split('\n').filter((l) => l.trim() !== '') },
                  'args',
                )
              }}
              className={`font-mono ${field}`}
            />
          </>
        )}
        {action.type === 'url' && (
          <input
            aria-label="URL"
            value={action.url}
            placeholder="https://example.com"
            onChange={(e) => onChange({ ...action, url: e.target.value }, 'url')}
            className={field}
          />
        )}
        {action.type === 'media' && (
          <>
            <select
              aria-label="Media key"
              value={action.key}
              onChange={(e) => onChange({ ...action, key: e.target.value as MediaKey })}
              className={field}
            >
              {MEDIA.map((m) => (
                <option key={m.key} value={m.key}>
                  {m.label}
                </option>
              ))}
            </select>
            {isMac() && <p className="text-xs text-amber-300">Not supported on macOS yet</p>}
          </>
        )}
        {action.type === 'sound' && (
          <>
            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={() => void chooseSound()}
                className="rounded bg-zinc-700 px-3 py-1 text-sm hover:bg-zinc-600"
              >
                {action.hash ? 'Change sound…' : 'Choose sound…'}
              </button>
              <span className="text-xs text-zinc-400">
                {action.hash ? `Sound ${action.hash}` : 'No sound chosen'}
              </span>
            </div>
            <label className="block text-sm">
              Volume: {action.volume}
              <input
                type="range"
                min={0}
                max={100}
                value={action.volume}
                onChange={(e) => onChange({ ...action, volume: Number(e.target.value) }, 'volume')}
                className="block w-full"
              />
            </label>
          </>
        )}
        {action.type === 'page' && (
          <>
            <select
              aria-label="Page operation"
              value={action.op}
              onChange={(e) => {
                const op = e.target.value as 'goto' | 'open' | 'back'
                const valid = (id: string | null | undefined) =>
                  deck.pages.some((p) => p.id === id && (op === 'goto' || p.parent !== null))
                const pick = valid(action.target)
                  ? action.target
                  : (deck.pages.find((p) => valid(p.id))?.id ?? '')
                onChange(
                  op === 'back'
                    ? { type: 'page', op, target: null }
                    : { type: 'page', op, target: pick },
                )
              }}
              className={field}
            >
              <option value="goto">Go to page</option>
              <option value="open">Open folder</option>
              <option value="back">Back</option>
            </select>
            {action.op !== 'back' && (
              <select
                aria-label="Target page"
                value={action.target ?? ''}
                onChange={(e) => onChange({ ...action, target: e.target.value })}
                className={field}
              >
                <option value="" disabled>
                  Choose a {action.op === 'open' ? 'folder' : 'page'}…
                </option>
                {deck.pages
                  .filter((p) => action.op === 'goto' || p.parent !== null)
                  .map((p) => (
                    <option key={p.id} value={p.id}>
                      {p.parent !== null ? '📁 ' : ''}
                      {p.name}
                    </option>
                  ))}
              </select>
            )}
            <p className="text-xs text-zinc-500">Page actions only work on the phone.</p>
          </>
        )}
      </div>
      <Alert message={error} />
      {action.type !== 'page' && (
        <div className="mt-3">
          <RunButton action={action} />
        </div>
      )}
    </fieldset>
  )
}
