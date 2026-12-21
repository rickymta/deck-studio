import { useCallback, useEffect, useRef, useState } from 'react'
import {
  ACTION_TYPES,
  defaultAction,
  type ActionDef,
  type DeckConfig,
  type MediaKey,
  type ObsOp,
  type SystemOp,
  obsRequiredFields,
} from '../../lib/deck'
import { SOUND_FILTER, importSound, isLinux, isMac, pickFile, runAction } from '../../lib/deckApi'
import { obsLists, type ObsLists } from '../../lib/obsApi'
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

const OBS_OPS: { op: ObsOp; label: string }[] = [
  { op: 'toggleRecord', label: 'Start / stop recording' },
  { op: 'toggleStream', label: 'Start / stop streaming' },
  { op: 'setScene', label: 'Switch scene' },
  { op: 'toggleMute', label: 'Mute / unmute a source' },
  { op: 'toggleSource', label: 'Show / hide a source in a scene' },
]
const SYSTEM_OPS: { op: SystemOp; label: string }[] = [
  { op: 'volume', label: 'Volume (slider)' },
  { op: 'mute', label: 'Mute speakers' },
  { op: 'micMute', label: 'Mute microphone' },
]

const field = 'w-full rounded border border-zinc-700 bg-zinc-800 px-2 py-1 text-sm'
const COUNTDOWN_S = 2

/** Run: hotkeys fire into the focused window (DeckStudio itself), so they wait 2 s, cancelable. */
function RunButton({ action }: { action: ActionDef }) {
  const [count, setCount] = useState<number | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [done, setDone] = useState(false)
  const [level, setLevel] = useState<number | null>(null)
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined)

  useEffect(() => () => clearTimeout(timer.current), [])
  useEffect(() => {
    clearTimeout(timer.current)
    setCount(null) // eslint-disable-line react-hooks/set-state-in-effect -- reset when the action changes
    setDone(false)
    setLevel(null)
    setError(null)
  }, [action])

  const fire = () => {
    setCount(null)
    runAction(action)
      .then((l) => {
        setLevel(l)
        setDone(true)
      })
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
          {level !== null ? `Volume: ${level}%` : 'Done.'}
        </p>
      )}
      <Alert message={error} />
    </div>
  )
}

function ObsFields({
  action,
  onChange,
  focusField,
}: {
  action: Extract<ActionDef, { type: 'obs' }>
  onChange: (a: ActionDef, coalesce?: string) => void
  focusField?: 'scene' | 'source' | null
}) {
  const [lists, setLists] = useState<{ status: 'loading' | 'ready' | 'offline'; data?: ObsLists }>({
    status: 'loading',
  })
  const box = useRef<HTMLDivElement>(null)
  const focused = useRef(false)
  const alive = useRef(true)
  const refresh = useCallback(() => {
    obsLists()
      .then((data) => alive.current && setLists({ status: 'ready', data }))
      .catch(() => alive.current && setLists({ status: 'offline' }))
  }, [])
  useEffect(() => {
    alive.current = true
    refresh()
    return () => {
      alive.current = false
    }
  }, [refresh])
  // Focus once, after the lists settled (the field swaps between input and select).
  useEffect(() => {
    if (!focusField || focused.current || lists.status === 'loading') return
    focused.current = true
    box.current?.querySelector<HTMLElement>(`[data-obs-field="${focusField}"]`)?.focus()
  }, [focusField, lists.status])

  const need = obsRequiredFields(action.op)
  const data = lists.data
  const scene = action.scene ?? ''
  const source = action.source ?? ''
  const sourceOptions = !data
    ? []
    : action.op === 'toggleSource'
      ? data.items.filter((i) => i.scene === scene).map((i) => i.source)
      : data.inputs

  const pick = (
    label: string,
    key: 'scene' | 'source',
    value: string,
    options: string[],
    disabled = false,
  ) =>
    data ? (
      <select
        aria-label={label}
        data-obs-field={key}
        value={value}
        disabled={disabled}
        onChange={(e) => {
          const v = e.target.value
          // A source belongs to one scene: keep it only if the new scene has it.
          const keep =
            key === 'scene' &&
            action.op === 'toggleSource' &&
            data.items.some((i) => i.scene === v && i.source === source)
          onChange({
            ...action,
            [key]: v,
            ...(key === 'scene' && action.op === 'toggleSource' && !keep ? { source: '' } : {}),
          })
        }}
        className={field}
      >
        <option value="" disabled>
          {disabled ? 'Choose a scene first…' : `Choose a ${key}…`}
        </option>
        {value !== '' && !options.includes(value) && (
          <option value={value}>{value} (not in OBS)</option>
        )}
        {options.map((o) => (
          <option key={o} value={o}>
            {o}
          </option>
        ))}
      </select>
    ) : (
      <input
        aria-label={label}
        data-obs-field={key}
        value={value}
        placeholder={`OBS ${key} name`}
        onChange={(e) => onChange({ ...action, [key]: e.target.value }, key)}
        className={field}
      />
    )

  return (
    <div ref={box} className="space-y-2">
      <select
        aria-label="OBS operation"
        value={action.op}
        onChange={(e) => {
          const op = e.target.value as ObsOp
          const n = obsRequiredFields(op)
          onChange({
            type: 'obs',
            op,
            ...(n.scene ? { scene: action.scene ?? '' } : {}),
            ...(n.source ? { source: action.source ?? '' } : {}),
          })
        }}
        className={field}
      >
        {OBS_OPS.map((o) => (
          <option key={o.op} value={o.op}>
            {o.label}
          </option>
        ))}
      </select>
      {need.scene && pick('Scene', 'scene', scene, data?.scenes ?? [])}
      {need.source &&
        pick(
          'Source',
          'source',
          source,
          sourceOptions,
          action.op === 'toggleSource' && data !== undefined && scene === '',
        )}
      {(need.scene || need.source) && (
        <button
          type="button"
          onClick={refresh}
          className="rounded bg-zinc-700 px-3 py-1 text-sm hover:bg-zinc-600"
        >
          Refresh from OBS
        </button>
      )}
      {lists.status === 'offline' && (need.scene || need.source) && (
        <p className="text-xs text-amber-300">
          OBS is not connected, so names are typed by hand. They must match OBS exactly.
        </p>
      )}
    </div>
  )
}

export default function ActionForm({
  action,
  deck,
  onChange,
  onPatchAction,
  focusField,
}: {
  focusField?: 'scene' | 'source' | null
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
        {action.type === 'obs' && (
          <ObsFields action={action} onChange={onChange} focusField={focusField} />
        )}
        {action.type === 'system' && (
          <>
            <select
              aria-label="System operation"
              value={action.op}
              onChange={(e) => onChange({ type: 'system', op: e.target.value as SystemOp })}
              className={field}
            >
              {SYSTEM_OPS.map((o) => (
                <option key={o.op} value={o.op}>
                  {o.label}
                </option>
              ))}
            </select>
            {isLinux() && <p className="text-xs text-amber-300">Not supported on this OS</p>}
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
