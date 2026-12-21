import { invoke } from '@tauri-apps/api/core'
import { useCallback, useRef, useState } from 'react'
import {
  LEAD_OPTIONS,
  applyAlertsDraft,
  validateAlerts,
  type AlertSettings,
  type LeadMinutes,
} from '../lib/dashboard'
import { useDashboardChanged } from '../lib/useDashboardChanged'
import Alert from './Alert'

const KINDS: ['alerts'] = ['alerts']
const field =
  'rounded border border-zinc-700 bg-zinc-800 px-3 py-1 text-zinc-100 [color-scheme:dark] disabled:opacity-40'

/** Number field that keeps its own text so an empty or half-typed value is never sent. */
function NumberField({
  label,
  value,
  disabled,
  onEdit,
}: {
  label: string
  value: number
  disabled: boolean
  /** Called with `NaN` for an empty or half-typed value. */
  onEdit: (n: number) => void
}) {
  const [text, setText] = useState(String(value))
  const [seen, setSeen] = useState(value)
  if (!Object.is(seen, value)) {
    // The stored value changed (reload or event): show it instead of the stale text.
    setSeen(value)
    setText(String(value))
  }
  return (
    <label className="flex items-center justify-between gap-3">
      {label}
      <input
        type="number"
        aria-label={label}
        value={text}
        disabled={disabled}
        onChange={(e) => {
          setText(e.target.value)
          const n = Number(e.target.value)
          onEdit(e.target.value.trim() === '' || !Number.isFinite(n) ? NaN : n)
        }}
        className={`w-24 ${field}`}
      />
    </label>
  )
}

export default function NotificationSettings() {
  // The draft is what the fields show; it is saved only while it is valid as a whole.
  const [draft, setDraft] = useState<AlertSettings | null>(null)
  const [failure, setFailure] = useState<string | null>(null)
  const [loadError, setLoadError] = useState<string | null>(null)
  const [liveError, setLiveError] = useState<string | null>(null)
  const edits = useRef(0)
  const chain = useRef<Promise<void>>(Promise.resolve())

  const load = useCallback(() => {
    const seen = edits.current
    invoke<AlertSettings>('get_alerts')
      .then((next) => {
        // An edit made while this was in flight is newer than what the backend sent.
        if (edits.current !== seen) return
        setDraft(next)
        setLoadError(null)
      })
      .catch((e: unknown) => setLoadError(String(e)))
  }, [])
  useDashboardChanged(KINDS, load, setLiveError)

  const edit = (patch: Partial<AlertSettings>) => {
    if (!draft) return
    const r = applyAlertsDraft(draft, patch)
    edits.current += 1
    setDraft(r.draft)
    setFailure(null)
    const toSave = r.save
    if (!toSave) return
    // Saves run one after another so an older response can never land after a newer one.
    chain.current = chain.current.then(() =>
      invoke('set_alerts', { alerts: toSave }).then(
        () => undefined,
        (e: unknown) => {
          setFailure(String(e))
          load()
        },
      ),
    )
  }

  const alerts = draft
  const invalid = alerts ? validateAlerts(alerts) : null
  const shown = invalid ?? failure

  const body = alerts && (
    <div className="mt-2 space-y-3 rounded-lg border border-zinc-800 p-4">
      <label className="flex items-center gap-2">
        <input
          type="checkbox"
          role="switch"
          checked={alerts.todoReminders}
          onChange={(e) => edit({ todoReminders: e.target.checked })}
        />
        Due-date reminders
      </label>
      <label className="flex items-center justify-between gap-3">
        Remind before timed to-dos
        <select
          aria-label="Remind before timed to-dos"
          value={alerts.leadMinutes}
          disabled={!alerts.todoReminders}
          onChange={(e) => edit({ leadMinutes: Number(e.target.value) as LeadMinutes })}
          className={field}
        >
          {LEAD_OPTIONS.map((o) => (
            <option key={o.value} value={o.value}>
              {o.label}
            </option>
          ))}
        </select>
      </label>
      <label className="flex items-center justify-between gap-3">
        Reminder time for date-only to-dos
        <input
          type="time"
          aria-label="Reminder time for date-only to-dos"
          value={alerts.dayTime}
          disabled={!alerts.todoReminders}
          onChange={(e) => edit({ dayTime: e.target.value })}
          className={field}
        />
      </label>
      <label className="flex items-center gap-2">
        <input
          type="checkbox"
          role="switch"
          checked={alerts.batteryAlerts}
          onChange={(e) => edit({ batteryAlerts: e.target.checked })}
        />
        Low phone battery
      </label>
      <NumberField
        label="Warn at (%)"
        value={alerts.batteryFirst}
        disabled={!alerts.batteryAlerts}
        onEdit={(n) => edit({ batteryFirst: n })}
      />
      <NumberField
        label="Warn again at (%)"
        value={alerts.batterySecond}
        disabled={!alerts.batteryAlerts}
        onEdit={(n) => edit({ batterySecond: n })}
      />
    </div>
  )

  return (
    <section className="mt-8">
      <h2 className="text-sm uppercase tracking-wide text-zinc-400">Notifications</h2>
      <Alert message={shown} />
      <Alert message={loadError} />
      <Alert message={liveError} />
      {body}
    </section>
  )
}
