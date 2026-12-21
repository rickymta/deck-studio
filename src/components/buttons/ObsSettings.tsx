import { useCallback, useEffect, useId, useRef, useState } from 'react'
import {
  getObsSettings,
  obsStatus,
  saveObsSettings,
  setObsPassword,
  statusLabel,
  testObs,
  useLive,
  type ObsSettings as Settings,
  type ObsTestResult,
} from '../../lib/obsApi'
import Alert from '../Alert'

const input = 'rounded border border-zinc-700 bg-zinc-800 px-2 py-1 text-sm'
const btn = 'rounded bg-zinc-700 px-3 py-1 text-sm hover:bg-zinc-600 disabled:opacity-40'

export default function ObsSettings() {
  const [open, setOpen] = useState(false)
  const status = useLive(obsStatus, 'obs-status')
  const panelId = useId()
  return (
    <section aria-label="OBS">
      <div className="flex items-center gap-2">
        <button
          type="button"
          aria-expanded={open}
          aria-controls={panelId}
          onClick={() => setOpen((o) => !o)}
          className={btn}
        >
          OBS…
        </button>
        <span role="status" aria-label="OBS connection" className="text-sm text-zinc-400">
          OBS: {statusLabel(status)}
        </span>
        {status?.detail && status.state !== 'connected' && (
          <span className="text-xs text-zinc-500">{status.detail}</span>
        )}
      </div>
      <div id={panelId} hidden={!open}>
        {open && <Form />}
      </div>
    </section>
  )
}

function Form() {
  const [settings, setSettings] = useState<Settings | null>(null)
  const [loadError, setLoadError] = useState<string | null>(null)
  const [enabled, setEnabled] = useState(false)
  const [host, setHost] = useState('')
  const [port, setPort] = useState('')
  const [password, setPassword] = useState('')
  const [error, setError] = useState<string | null>(null)
  const [saved, setSaved] = useState<string | null>(null)
  const [test, setTest] = useState<ObsTestResult | 'running' | null>(null)
  const [busy, setBusy] = useState(false)
  const testSeq = useRef(0)
  // Editing the connection invalidates a shown (or still running) test result.
  const edited = () => {
    testSeq.current++
    setTest(null)
  }

  const apply = useCallback((s: Settings) => {
    setSettings(s)
    setEnabled(s.enabled)
    setHost(s.host)
    setPort(String(s.port))
  }, [])

  useEffect(() => {
    let active = true
    getObsSettings()
      .then((s) => active && apply(s))
      .catch((e: unknown) => active && setLoadError(String(e)))
    return () => {
      active = false
    }
  }, [apply])

  const refreshFlags = () =>
    getObsSettings()
      .then((s) => setSettings(s))
      .catch((e: unknown) => setError(String(e)))

  const portNum = Number(port)
  const portOk = /^\d+$/.test(port) && portNum >= 1 && portNum <= 65535
  const hostOk = host.trim() !== ''

  const save = async () => {
    setError(null)
    setSaved(null)
    if (!hostOk) return setError('Enter the OBS host, for example 127.0.0.1.')
    if (!portOk) return setError('The port must be a number from 1 to 65535.')
    setBusy(true)
    try {
      await saveObsSettings(enabled, host.trim(), portNum)
      setSaved('Settings saved')
      await refreshFlags()
    } catch (e) {
      setError(String(e))
    } finally {
      setBusy(false)
    }
  }

  const savePassword = async () => {
    setError(null)
    setSaved(null)
    setBusy(true)
    try {
      await setObsPassword(password)
      setPassword('')
      setSaved('Saved')
      await refreshFlags()
    } catch (e) {
      setError(String(e))
    } finally {
      setBusy(false)
    }
  }

  const clearPassword = async () => {
    setError(null)
    setSaved(null)
    setBusy(true)
    try {
      await setObsPassword(null)
      setPassword('')
      setSaved('Password cleared')
      await refreshFlags()
    } catch (e) {
      setError(String(e))
    } finally {
      setBusy(false)
    }
  }

  const runTest = async () => {
    setError(null)
    if (!hostOk || !portOk) return setError('Enter a host and a port from 1 to 65535 first.')
    const seq = ++testSeq.current
    setTest('running')
    try {
      const r = await testObs(enabled, host.trim(), portNum, password)
      if (seq === testSeq.current) setTest(r)
    } catch (e) {
      if (seq === testSeq.current) setTest({ ok: false, error: String(e) })
    }
  }

  if (loadError) return <Alert message={`Cannot read the OBS settings: ${loadError}`} />
  if (!settings) return <p className="mt-2 text-sm text-zinc-400">Loading…</p>

  return (
    <div className="mt-2 space-y-3 rounded-lg border border-zinc-800 p-3">
      {settings.settingsError && (
        <div
          role="alert"
          className="rounded-lg border border-red-500 bg-red-950 p-3 text-sm text-red-200"
        >
          obs.json is corrupt — changes are not saved until you fix or delete it
          <p className="mt-1 break-words font-mono text-xs">{settings.settingsError}</p>
        </div>
      )}
      {settings.passwordFallback && (
        <div
          role="alert"
          className="rounded-lg border border-amber-500 bg-amber-950 p-3 text-sm text-amber-200"
        >
          No system keychain — the OBS password is stored in a private file
        </div>
      )}
      <label className="flex items-center gap-2 text-sm">
        <input
          type="checkbox"
          checked={enabled}
          onChange={(e) => {
            setEnabled(e.target.checked)
            edited()
          }}
        />
        Connect to OBS
      </label>
      <div className="flex flex-wrap gap-3">
        <label className="block text-sm">
          <span className="text-xs uppercase tracking-wide text-zinc-400">Address</span>
          <input
            value={host}
            onChange={(e) => {
              setHost(e.target.value)
              edited()
            }}
            spellCheck={false}
            className={`mt-1 block w-48 ${input}`}
          />
        </label>
        <label className="block text-sm">
          <span className="text-xs uppercase tracking-wide text-zinc-400">Port</span>
          <input
            value={port}
            inputMode="numeric"
            onChange={(e) => {
              setPort(e.target.value)
              edited()
            }}
            className={`mt-1 block w-24 ${input}`}
          />
        </label>
      </div>
      <div className="flex flex-wrap items-center gap-2">
        <button type="button" onClick={() => void save()} disabled={busy} className={btn}>
          Save settings
        </button>
        <button
          type="button"
          onClick={() => void runTest()}
          disabled={busy || test === 'running'}
          className={btn}
        >
          {test === 'running' ? 'Testing…' : 'Test'}
        </button>
        {test && test !== 'running' && test.ok && (
          <span role="status" className="text-sm text-emerald-400">
            Connected — OBS WebSocket {test.version}
          </span>
        )}
      </div>
      {test && test !== 'running' && !test.ok && <Alert message={test.error} />}
      <div className="flex flex-wrap items-end gap-2">
        <label className="block text-sm">
          <span className="text-xs uppercase tracking-wide text-zinc-400">Password</span>
          <input
            type="password"
            autoComplete="off"
            value={password}
            placeholder={settings.hasPassword ? 'Saved' : ''}
            onChange={(e) => setPassword(e.target.value)}
            className={`mt-1 block w-56 ${input}`}
          />
        </label>
        <button
          type="button"
          onClick={() => void savePassword()}
          disabled={busy || password === ''}
          className={btn}
        >
          Set password
        </button>
        <button
          type="button"
          onClick={() => void clearPassword()}
          disabled={busy || !settings.hasPassword}
          className={btn}
        >
          Clear password
        </button>
      </div>
      {password !== '' && <p className="text-xs text-amber-300">Press Set to save the password</p>}
      {saved && (
        <p role="status" className="text-sm text-emerald-400">
          {saved}
        </p>
      )}
      <Alert message={error} />
    </div>
  )
}
