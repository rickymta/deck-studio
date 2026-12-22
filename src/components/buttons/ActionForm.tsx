import { useCallback, useEffect, useRef, useState } from 'react'
import {
  ACTION_TYPES,
  defaultAction,
  type ActionDef,
  type BrightnessOp,
  type DeckConfig,
  type FocusField,
  type MediaKey,
  type Metric,
  type ObsOp,
  type PowerOp,
  type SystemOp,
  commandHash,
  obsRequiredFields,
} from '../../lib/deck'
import {
  SOUND_FILTER,
  commandOutput,
  importSound,
  isLinux,
  isMac,
  pickFile,
  pickFolder,
  runAction,
  runPowerConfirmed,
  type CommandOutput,
} from '../../lib/deckApi'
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

const POWER_OPS: { op: PowerOp; label: string }[] = [
  { op: 'sleep', label: 'Sleep' },
  { op: 'restart', label: 'Restart' },
  { op: 'shutdown', label: 'Shut down' },
]
const METRICS: { metric: Metric; label: string }[] = [
  { metric: 'cpu', label: 'CPU usage' },
  { metric: 'ram', label: 'RAM usage' },
  { metric: 'gpu', label: 'GPU usage' },
  { metric: 'net', label: 'Network speed' },
]
const BRIGHTNESS_OPS: { op: BrightnessOp; label: string }[] = [
  { op: 'up', label: 'Brighter (+10%)' },
  { op: 'down', label: 'Dimmer (−10%)' },
]
export const HOLD_MS = 1500

const field = 'w-full rounded border border-zinc-700 bg-zinc-800 px-2 py-1 text-sm'
const COUNTDOWN_S = 2

/** Run: hotkeys fire into the focused window (DeckStudio itself), so they wait 2 s, cancelable. */
function RunButton({
  action,
  buttonId,
  saved,
  onRan,
}: {
  action: ActionDef
  buttonId: string
  /** The button is in the stored deck: command and timer try-its run under its id. */
  saved: boolean
  onRan?: () => void
}) {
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
    runAction(action, saved ? buttonId : undefined)
      .then((l) => {
        setLevel(l)
        setDone(true)
        onRan?.()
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

  if (action.type === 'timer' && !saved)
    return <p className="text-xs text-zinc-500">Save first to try the timer.</p>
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

/** Press and hold for 1.5 s to run a power action; releasing early cancels. */
function HoldToRun({ op }: { op: PowerOp }) {
  const [progress, setProgress] = useState(0)
  const [error, setError] = useState<string | null>(null)
  const [done, setDone] = useState(false)
  const raf = useRef<number | undefined>(undefined)
  const holding = useRef(false)

  const stop = useCallback(() => {
    holding.current = false
    if (raf.current !== undefined) cancelAnimationFrame(raf.current)
    raf.current = undefined
    setProgress(0)
  }, [])
  useEffect(() => stop, [stop])
  // rAF pauses in a background tab: a stale start time would fire at once on return.
  useEffect(() => {
    const onHide = () => {
      if (document.visibilityState === 'hidden') stop()
    }
    window.addEventListener('blur', stop)
    document.addEventListener('visibilitychange', onHide)
    return () => {
      window.removeEventListener('blur', stop)
      document.removeEventListener('visibilitychange', onHide)
    }
  }, [stop])
  useEffect(() => {
    stop() // eslint-disable-line react-hooks/set-state-in-effect -- reset when the operation changes
    setDone(false)
    setError(null)
  }, [op, stop])

  const start = () => {
    if (holding.current) return
    holding.current = true
    setError(null)
    setDone(false)
    const t0 = performance.now()
    const step = () => {
      if (!holding.current) return
      const p = Math.min(1, (performance.now() - t0) / HOLD_MS)
      setProgress(p)
      if (p >= 1) {
        stop()
        runPowerConfirmed(op)
          .then(() => setDone(true))
          .catch((e: unknown) => setError(String(e)))
        return
      }
      raf.current = requestAnimationFrame(step)
    }
    raf.current = requestAnimationFrame(step)
  }

  return (
    <div>
      <button
        type="button"
        aria-describedby="hold-hint"
        onContextMenu={(e) => e.preventDefault()}
        onPointerDown={(e) => {
          // Only the primary button (or touch/pen) may run a power action.
          if (e.pointerType === 'mouse' && e.button !== 0) return
          start()
        }}
        onPointerUp={stop}
        onPointerLeave={stop}
        onPointerCancel={stop}
        onBlur={stop}
        onKeyDown={(e) => {
          if ((e.key === ' ' || e.key === 'Enter') && !e.repeat) {
            e.preventDefault()
            start()
          }
        }}
        onKeyUp={(e) => {
          if (e.key === ' ' || e.key === 'Enter') stop()
        }}
        className="relative overflow-hidden rounded bg-red-800 px-3 py-1 text-sm hover:bg-red-700"
      >
        <span
          role={progress > 0 ? 'progressbar' : undefined}
          aria-label="Hold progress"
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={Math.round(progress * 100)}
          className="absolute inset-y-0 left-0 bg-red-400/60"
          style={{ width: `${progress * 100}%` }}
        />
        <span className="relative">Hold to run</span>
      </button>
      <p id="hold-hint" className="mt-1 text-xs text-amber-300">
        Hold for 1.5 s to run this on this computer — it acts immediately.
      </p>
      {done && (
        <p role="status" className="mt-1 text-xs text-emerald-400">
          Done.
        </p>
      )}
      <Alert message={error} />
    </div>
  )
}

function CommandFields({
  action,
  buttonId,
  argsText,
  setArgsText,
  onChange,
  onPatchAction,
  onAllowCommand,
  refreshKey,
}: {
  action: Extract<ActionDef, { type: 'command' }>
  buttonId: string
  argsText: string
  setArgsText: (t: string) => void
  onChange: (a: ActionDef, coalesce?: string) => void
  onPatchAction: (f: (a: ActionDef) => ActionDef) => void
  onAllowCommand: (buttonId: string) => Promise<void>
  /** Bumps after a Run, so "Last run" refetches. */
  refreshKey: number
}) {
  const [error, setError] = useState<string | null>(null)
  const [hash, setHash] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const [output, setOutput] = useState<CommandOutput | null | 'none'>('none')
  const [outputError, setOutputError] = useState<string | null>(null)

  useEffect(() => {
    let alive = true
    commandHash(action.program, action.args, action.cwd)
      .then((h) => alive && setHash(h))
      .catch(() => alive && setHash(null))
    return () => {
      alive = false
    }
  }, [action.program, action.args, action.cwd])

  const refresh = useCallback(() => {
    commandOutput(buttonId)
      .then((o) => {
        setOutput(o)
        setOutputError(null)
      })
      .catch((e: unknown) => setOutputError(String(e)))
  }, [buttonId])
  useEffect(() => {
    refresh()
    // A run ends later than it starts: look again for a few seconds after Run.
    if (refreshKey === 0) return
    const iv = setInterval(refresh, 1000)
    const stop = setTimeout(() => clearInterval(iv), 10_000)
    return () => {
      clearInterval(iv)
      clearTimeout(stop)
    }
  }, [refresh, refreshKey])

  const unconfirmed = hash !== null && action.program.trim() !== '' && action.confirmed !== hash
  const pick = async (kind: 'program' | 'cwd') => {
    setError(null)
    try {
      const path = kind === 'cwd' ? await pickFolder() : await pickFile()
      if (path)
        onPatchAction((a) =>
          a.type === 'command'
            ? kind === 'cwd'
              ? { ...a, cwd: path }
              : { ...a, program: path }
            : a,
        )
    } catch (e) {
      setError(String(e))
    }
  }
  const allow = async () => {
    setBusy(true)
    setError(null)
    try {
      await onAllowCommand(buttonId)
      refresh()
    } catch (e) {
      setError(String(e))
    } finally {
      setBusy(false)
    }
  }
  const btn = 'rounded bg-zinc-700 px-3 py-1 text-sm hover:bg-zinc-600'
  return (
    <>
      <div className="flex gap-2">
        <input
          aria-label="Command program"
          data-field="program"
          value={action.program}
          placeholder="Program path or name"
          onChange={(e) => onChange({ ...action, program: e.target.value }, 'program')}
          className={`min-w-0 flex-1 ${field}`}
        />
        <button
          type="button"
          aria-label="Choose program"
          onClick={() => void pick('program')}
          className={btn}
        >
          Choose…
        </button>
      </div>
      <textarea
        aria-label="Command arguments (one per line)"
        rows={3}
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
      <div className="flex gap-2">
        <input
          aria-label="Working folder"
          data-field="cwd"
          value={action.cwd ?? ''}
          placeholder="Working folder (optional)"
          onChange={(e) =>
            onChange({ ...action, cwd: e.target.value === '' ? null : e.target.value }, 'cwd')
          }
          className={`min-w-0 flex-1 ${field}`}
        />
        <button
          type="button"
          aria-label="Choose working folder"
          onClick={() => void pick('cwd')}
          className={btn}
        >
          Choose…
        </button>
        {action.cwd != null && (
          <button type="button" onClick={() => onChange({ ...action, cwd: null })} className={btn}>
            Clear
          </button>
        )}
      </div>
      {/(^|[\\/])git(\.exe)?$/i.test(action.program.trim()) && (
        <p className="text-xs text-zinc-500">Pick your repository folder.</p>
      )}
      {unconfirmed && (
        <div
          role="alert"
          className="rounded-lg border border-amber-500 bg-amber-950 p-3 text-sm text-amber-200"
        >
          <p>Anyone with a paired phone can run this command on this computer.</p>
          <button
            type="button"
            disabled={busy}
            onClick={() => void allow()}
            className="mt-2 rounded bg-amber-700 px-3 py-1 text-sm text-white hover:bg-amber-600 disabled:opacity-40"
          >
            {busy ? 'Allowing…' : 'Allow this command'}
          </button>
        </div>
      )}
      <Alert message={error} />
      <section aria-label="Last run" className="rounded border border-zinc-800 p-2">
        <div className="flex items-center justify-between">
          <span className="text-xs uppercase tracking-wide text-zinc-400">Last run</span>
          <button type="button" onClick={refresh} className="text-xs underline">
            Refresh
          </button>
        </div>
        {output === 'none' ? null : output === null ? (
          <p className="mt-1 text-xs text-zinc-500">Has not run yet.</p>
        ) : (
          <>
            <p className="mt-1 text-xs">Exit code: {output.exitCode}</p>
            <pre className="mt-1 max-h-40 overflow-auto whitespace-pre-wrap break-words font-mono text-xs text-zinc-300">
              {output.lines.join('\n')}
            </pre>
          </>
        )}
        <Alert message={outputError} />
      </section>
    </>
  )
}

function TimerField({
  minutes,
  onChange,
}: {
  minutes: number
  onChange: (a: ActionDef, coalesce?: string) => void
}) {
  const [text, setText] = useState(String(minutes))
  const [touched, setTouched] = useState(false)
  // Undo/redo changes the value from outside: follow it unless the text already means that value.
  if (text.trim() !== '' && Number(text) !== minutes && Number.isInteger(Number(text))) {
    setText(String(minutes))
  }
  const n = Number(text)
  const bad = text.trim() === '' || !Number.isInteger(n) || n < 1 || n > 180
  return (
    <label className="block text-sm">
      Minutes (1–180)
      <input
        type="number"
        aria-label="Timer minutes"
        min={1}
        max={180}
        step={1}
        value={text}
        onChange={(e) => {
          setText(e.target.value)
          const v = Number(e.target.value)
          if (e.target.value.trim() !== '' && Number.isInteger(v))
            onChange({ type: 'timer', minutes: v }, 'minutes')
        }}
        onBlur={() => setTouched(true)}
        className={`mt-1 ${field}`}
      />
      {touched && bad && (
        <span role="alert" className="mt-1 block text-xs text-red-300">
          timer minutes {text.trim() === '' ? 'are missing' : text} must be 1 to 180
        </span>
      )}
    </label>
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
  buttonId,
  onAllowCommand,
  saved,
  deck,
  onChange,
  onPatchAction,
  focusField,
}: {
  focusField?: FocusField | null
  buttonId: string
  /** The button is in the last saved deck. */
  saved: boolean
  onAllowCommand: (buttonId: string) => Promise<void>
  action: ActionDef
  deck: DeckConfig
  /** Applies to the newest action of this button, for results that arrive after an await. */
  onPatchAction: (f: (a: ActionDef) => ActionDef) => void
  onChange: (a: ActionDef, coalesce?: string) => void
}) {
  const [error, setError] = useState<string | null>(null)
  const hasArgs = action.type === 'launch' || action.type === 'command'
  const [argsText, setArgsText] = useState(hasArgs ? action.args.join('\n') : '')
  const [runTick, setRunTick] = useState(0)
  const root = useRef<HTMLFieldSetElement>(null)
  const focusedField = useRef(false)
  // Templates arrive with an empty field (shortcut, folder, program): focus it once.
  useEffect(() => {
    if (focusedField.current || !focusField || focusField === 'scene' || focusField === 'source')
      return
    focusedField.current = true
    root.current?.querySelector<HTMLElement>(`[data-field="${focusField}"]`)?.focus()
  }, [focusField])
  // Undo/redo (or any outside change) can alter the args: resync unless the text already parses to them.
  const outsideArgs = hasArgs ? action.args.join('\n') : ''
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
    <fieldset ref={root}>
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
          <ObsFields
            action={action}
            onChange={onChange}
            focusField={focusField === 'scene' || focusField === 'source' ? focusField : null}
          />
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
        {action.type === 'command' && (
          <CommandFields
            action={action}
            buttonId={buttonId}
            argsText={argsText}
            setArgsText={setArgsText}
            onChange={onChange}
            onPatchAction={onPatchAction}
            onAllowCommand={onAllowCommand}
            refreshKey={runTick}
          />
        )}
        {action.type === 'power' && (
          <select
            aria-label="Power operation"
            value={action.op}
            onChange={(e) => onChange({ type: 'power', op: e.target.value as PowerOp })}
            className={field}
          >
            {POWER_OPS.map((o) => (
              <option key={o.op} value={o.op}>
                {o.label}
              </option>
            ))}
          </select>
        )}
        {action.type === 'monitor' && (
          <select
            aria-label="Metric"
            value={action.metric}
            onChange={(e) => onChange({ type: 'monitor', metric: e.target.value as Metric })}
            className={field}
          >
            {METRICS.map((m) => (
              <option key={m.metric} value={m.metric}>
                {m.label}
              </option>
            ))}
          </select>
        )}
        {action.type === 'timer' && <TimerField minutes={action.minutes} onChange={onChange} />}
        {action.type === 'brightness' && (
          <>
            <select
              aria-label="Brightness operation"
              value={action.op}
              onChange={(e) => onChange({ type: 'brightness', op: e.target.value as BrightnessOp })}
              className={field}
            >
              {BRIGHTNESS_OPS.map((o) => (
                <option key={o.op} value={o.op}>
                  {o.label}
                </option>
              ))}
            </select>
            {(isMac() || isLinux()) && (
              <p className="text-xs text-amber-300">Not supported on this OS</p>
            )}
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
          {action.type === 'power' ? (
            <HoldToRun op={action.op} />
          ) : (
            <RunButton
              action={action}
              buttonId={buttonId}
              saved={saved}
              onRan={() => setRunTick((n) => n + 1)} />
          )}
        </div>
      )}
    </fieldset>
  )
}
