import { useCallback, useEffect, useRef, useState, type FormEvent } from 'react'
import {
  getObsSettings,
  saveObsSettings,
  setObsPassword,
  testObs,
  type ObsSettings,
  type ObsTestResult,
} from '../../lib/obsApi'
import Alert from '../Alert'
import Button from '../ui/Button'
import Field, { inputClass } from '../ui/Field'
import Toggle from '../ui/Toggle'

/** How to reach OBS. One button saves everything and tries the connection. */
export default function ObsForm() {
  const [settings, setSettings] = useState<ObsSettings | null>(null)
  const [loadError, setLoadError] = useState<string | null>(null)
  const [enabled, setEnabled] = useState(false)
  const [host, setHost] = useState('')
  const [port, setPort] = useState('')
  const [password, setPassword] = useState('')
  const [error, setError] = useState<string | null>(null)
  const [done, setDone] = useState<string | null>(null)
  const [test, setTest] = useState<ObsTestResult | 'running' | null>(null)
  const [busy, setBusy] = useState(false)
  // An edit or a newer test makes the result of an older one worthless.
  const turn = useRef(0)
  const edited = () => {
    turn.current++
    setTest(null)
    setDone(null)
    setError(null)
  }

  const apply = useCallback((s: ObsSettings) => {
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

  const save = async (e: FormEvent) => {
    e.preventDefault()
    if (busy) return
    edited()
    const address = host.trim()
    const portNum = Number(port)
    if (address === '') return setError('Enter the address of OBS, for example 127.0.0.1.')
    if (!/^\d+$/.test(port) || portNum < 1 || portNum > 65535) {
      return setError('The port must be a number from 1 to 65535.')
    }
    setBusy(true)
    try {
      await saveObsSettings(enabled, address, portNum)
      if (password !== '') {
        await setObsPassword(password)
        setPassword('')
      }
      setSettings(await getObsSettings())
    } catch (e) {
      setError(String(e))
      return
    } finally {
      setBusy(false)
    }
    if (!enabled) return setDone('Saved')
    const mine = ++turn.current
    setTest('running')
    // The password is stored by now.
    const result = await testObs(enabled, address, portNum).catch((e: unknown): ObsTestResult => ({
      ok: false,
      error: String(e),
    }))
    if (mine === turn.current) setTest(result)
  }

  const clearPassword = async () => {
    edited()
    setBusy(true)
    try {
      await setObsPassword(null)
      setPassword('')
      setSettings(await getObsSettings())
      setDone('Password cleared')
    } catch (e) {
      setError(String(e))
    } finally {
      setBusy(false)
    }
  }

  if (loadError) return <Alert message={`Cannot read the OBS settings: ${loadError}`} />
  if (!settings) return <p className="text-sm text-muted">Loading…</p>

  return (
    <form className="space-y-3" onSubmit={(e) => void save(e)}>
      {settings.settingsError && (
        <div
          role="alert"
          className="rounded-lg border border-danger/50 bg-danger/10 p-3 text-sm text-danger"
        >
          obs.json is corrupt — changes are not saved until you fix or delete it
          <p className="mt-1 break-words font-mono text-xs">{settings.settingsError}</p>
        </div>
      )}
      {settings.passwordFallback && (
        <div
          role="alert"
          className="rounded-lg border border-warn/40 bg-warn/10 p-3 text-sm text-warn"
        >
          No system keychain — the OBS password is stored in a private file
        </div>
      )}
      <p className="text-sm text-muted">
        In OBS, open Tools → WebSocket Server Settings, turn the server on and copy its port and
        password.
      </p>
      <Toggle
        label="Connect to OBS"
        checked={enabled}
        onChange={(next) => {
          setEnabled(next)
          edited()
        }}
      />
      <div className="flex flex-wrap items-end gap-3">
        <Field label="Address">
          <input
            value={host}
            onChange={(e) => {
              setHost(e.target.value)
              edited()
            }}
            spellCheck={false}
            className={`block w-48 ${inputClass}`}
          />
        </Field>
        <Field label="Port">
          <input
            value={port}
            inputMode="numeric"
            onChange={(e) => {
              setPort(e.target.value)
              edited()
            }}
            className={`block w-24 ${inputClass}`}
          />
        </Field>
        <Field label="Password">
          <input
            type="password"
            autoComplete="off"
            value={password}
            placeholder={settings.hasPassword ? 'Saved' : ''}
            onChange={(e) => {
              setPassword(e.target.value)
              edited()
            }}
            className={`block w-56 ${inputClass}`}
          />
        </Field>
        {settings.hasPassword && (
          <Button onClick={() => void clearPassword()} disabled={busy}>
            Clear password
          </Button>
        )}
      </div>
      <div className="flex flex-wrap items-center gap-3">
        <Button type="submit" variant="primary" disabled={busy || test === 'running'}>
          {test === 'running' ? 'Connecting…' : enabled ? 'Save and connect' : 'Save'}
        </Button>
        {(done || (test && test !== 'running' && test.ok)) && (
          <span role="status" className="text-sm text-accent">
            {done ?? (test && test !== 'running' && test.ok && `Connected — OBS ${test.version}`)}
          </span>
        )}
      </div>
      <Alert message={error ?? (test && test !== 'running' && !test.ok ? test.error : null)} />
    </form>
  )
}
