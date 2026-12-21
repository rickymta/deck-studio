import { invoke } from '@tauri-apps/api/core'
import { useCallback, useState } from 'react'
import {
  LEAD_OPTIONS,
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
  onValid,
  onInvalid,
}: {
  label: string
  value: number
  disabled: boolean
  onValid: (n: number) => void
  onInvalid: (text: string) => void
}) {
  const [text, setText] = useState(String(value))
  const [seen, setSeen] = useState(value)
  if (seen !== value) {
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
          if (e.target.value.trim() === '' || !Number.isFinite(n)) onInvalid(e.target.value)
          else onValid(n)
        }}
        className={`w-24 ${field}`}
      />
    </label>
  )
}

export default function NotificationSettings() {
  const [alerts, setAlerts] = useState<AlertSettings | null>(null)
  const [failure, setFailure] = useState<string | null>(null)
  const [loadError, setLoadError] = useState<string | null>(null)
  const [liveError, setLiveError] = useState<string | null>(null)

  const load = useCallback(() => {
    invoke<AlertSettings>('get_alerts')
      .then((next) => {
        setAlerts(next)
        setLoadError(null)
      })
      .catch((e: unknown) => setLoadError(String(e)))
  }, [])
  useDashboardChanged(KINDS, load, setLiveError)

  const save = (next: AlertSettings) => {
    const problem = validateAlerts(next)
    if (problem) {
      setFailure(problem)
      return
    }
    invoke('set_alerts', { alerts: next })
      .then(() => {
        setAlerts(next)
        setFailure(null)
      })
      .catch((e: unknown) => {
        setFailure(String(e))
        load()
      })
  }

  const body = alerts && (
    <div className="mt-2 space-y-3 rounded-lg border border-zinc-800 p-4">
      <label className="flex items-center gap-2">
        <input
          type="checkbox"
          role="switch"
          checked={alerts.todoReminders}
          onChange={(e) => save({ ...alerts, todoReminders: e.target.checked })}
        />
        Due-date reminders
      </label>
      <label className="flex items-center justify-between gap-3">
        Remind before timed to-dos
        <select
          aria-label="Remind before timed to-dos"
          value={alerts.leadMinutes}
          disabled={!alerts.todoReminders}
          onChange={(e) => save({ ...alerts, leadMinutes: Number(e.target.value) as LeadMinutes })}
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
          onChange={(e) => {
            // An empty value means the field is mid-edit or cleared: do not send it.
            if (e.target.value === '') setFailure('dayTime must be HH:MM')
            else save({ ...alerts, dayTime: e.target.value })
          }}
          className={field}
        />
      </label>
      <label className="flex items-center gap-2">
        <input
          type="checkbox"
          role="switch"
          checked={alerts.batteryAlerts}
          onChange={(e) => save({ ...alerts, batteryAlerts: e.target.checked })}
        />
        Low phone battery
      </label>
      <NumberField
        label="Warn at (%)"
        value={alerts.batteryFirst}
        disabled={!alerts.batteryAlerts}
        onValid={(n) => save({ ...alerts, batteryFirst: n })}
        onInvalid={() => setFailure('battery levels must satisfy 5 ≤ warn again < warn at ≤ 50')}
      />
      <NumberField
        label="Warn again at (%)"
        value={alerts.batterySecond}
        disabled={!alerts.batteryAlerts}
        onValid={(n) => save({ ...alerts, batterySecond: n })}
        onInvalid={() => setFailure('battery levels must satisfy 5 ≤ warn again < warn at ≤ 50')}
      />
    </div>
  )

  return (
    <section className="mt-8">
      <h2 className="text-sm uppercase tracking-wide text-zinc-400">Notifications</h2>
      <Alert message={failure} />
      <Alert message={loadError} />
      <Alert message={liveError} />
      {body}
    </section>
  )
}
