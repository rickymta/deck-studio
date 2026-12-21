import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { disable, enable, isEnabled } from '@tauri-apps/plugin-autostart'
import { useCallback, useEffect, useState } from 'react'
import ButtonsPanel from './components/buttons/ButtonsPanel'
import DashboardPanel from './components/DashboardPanel'
import DeviceList from './components/DeviceList'
import PairingPanel from './components/PairingPanel'
import type { DevicesChanged, DeviceView } from './lib/pairing'
import { endpoints, type ServerInfo } from './lib/serverInfo'

const POLL_MS = 2000

export default function App() {
  const [info, setInfo] = useState<ServerInfo | null>(null)
  const [failure, setFailure] = useState<string | null>(null)
  const [devices, setDevices] = useState<DeviceView[]>([])
  const [deviceFailure, setDeviceFailure] = useState<string | null>(null)
  const [autostart, setAutostart] = useState<boolean | null>(null)
  const [autostartFailure, setAutostartFailure] = useState<string | null>(null)
  const [now, setNow] = useState(() => Date.now())
  const [tab, setTab] = useState<'devices' | 'dashboard' | 'buttons'>('devices')
  const [buttonsDirty, setButtonsDirty] = useState(false)

  const refreshDevices = useCallback(() => {
    invoke<DeviceView[]>('list_devices')
      .then((next) => {
        setDevices(next)
        setDeviceFailure(null)
      })
      .catch((e: unknown) => setDeviceFailure(String(e)))
  }, [])

  useEffect(() => {
    // Load once on mount: events emitted before the listener attaches are lost.
    let active = true
    let unlisten: (() => void) | undefined
    void listen<DevicesChanged>('devices-changed', refreshDevices).then((fn) => {
      if (active) unlisten = fn
      else fn()
    })
    refreshDevices()
    const timer = setInterval(() => setNow(Date.now()), 30_000)
    return () => {
      active = false
      unlisten?.()
      clearInterval(timer)
    }
  }, [refreshDevices])

  useEffect(() => {
    let active = true
    isEnabled()
      .then((enabled) => {
        if (active) setAutostart(enabled)
      })
      .catch((e: unknown) => {
        if (active) setAutostartFailure(String(e))
      })
    return () => {
      active = false
    }
  }, [])

  const toggleAutostart = (next: boolean) => {
    setAutostartFailure(null)
    ;(next ? enable() : disable())
      .then(() => setAutostart(next))
      .catch((e: unknown) => setAutostartFailure(String(e)))
  }

  useEffect(() => {
    let active = true
    const poll = () => {
      invoke<ServerInfo>('server_info')
        .then((next) => {
          if (!active) return
          setInfo(next)
          setFailure(null)
        })
        .catch((e: unknown) => {
          if (active) setFailure(String(e))
        })
    }
    poll()
    const timer = setInterval(poll, POLL_MS)
    return () => {
      active = false
      clearInterval(timer)
    }
  }, [])

  const error = info?.error ?? failure
  const list = info ? endpoints(info) : []
  const connected = info?.connected ?? 0

  return (
    <main className="min-h-screen bg-zinc-900 p-8 text-zinc-100">
      <h1 className="text-2xl font-semibold">DeckStudio</h1>
      <div role="tablist" className="mt-4 flex gap-2 border-b border-zinc-800">
        {(['devices', 'dashboard', 'buttons'] as const).map((t) => (
          <button
            key={t}
            type="button"
            role="tab"
            aria-selected={tab === t}
            onClick={() => setTab(t)}
            className={`px-3 py-2 text-sm ${tab === t ? 'border-b-2 border-zinc-100 text-zinc-100' : 'text-zinc-400 hover:text-zinc-200'}`}
          >
            {t === 'devices' ? 'Devices' : t === 'dashboard' ? 'Dashboard' : 'Buttons'}
            {t === 'buttons' && buttonsDirty && <span aria-label="unsaved changes"> •</span>}
          </button>
        ))}
      </div>
      {tab !== 'buttons' && buttonsDirty && (
        <p role="status" className="mt-3 text-sm text-amber-300">
          The Buttons tab has unsaved changes.{' '}
          <button type="button" onClick={() => setTab('buttons')} className="underline">
            Go back and save
          </button>
        </p>
      )}
      {tab === 'dashboard' && <DashboardPanel />}
      <div hidden={tab !== 'buttons'}>
        <ButtonsPanel onDirtyChange={setButtonsDirty} />
      </div>
      <div hidden={tab !== 'devices'}>
        <PairingPanel devices={devices} />
        {error && (
          <div
            role="alert"
            className="mt-6 rounded-lg border border-red-500 bg-red-950 p-4 text-red-200"
          >
            {error}
          </div>
        )}
        {deviceFailure && (
          <div
            role="alert"
            className="mt-6 rounded-lg border border-red-500 bg-red-950 p-4 text-red-200"
          >
            {deviceFailure}
          </div>
        )}
        <DeviceList devices={devices} now={now} onChanged={refreshDevices} />
        <section className="mt-8">
          <h2 className="text-sm uppercase tracking-wide text-zinc-400">
            Or enter one of these addresses on your phone
          </h2>
          {list.length > 0 ? (
            <ul className="mt-2 space-y-1 font-mono text-xl">
              {list.map((endpoint) => (
                <li key={endpoint}>{endpoint}</li>
              ))}
            </ul>
          ) : (
            !error && <p className="mt-2 text-zinc-400">No network address found.</p>
          )}
        </section>
        <section className="mt-8">
          <label className="flex items-center gap-2">
            <input
              type="checkbox"
              checked={autostart ?? false}
              disabled={autostart === null}
              onChange={(e) => toggleAutostart(e.target.checked)}
            />
            Start with system
          </label>
          {autostartFailure && (
            <div
              role="alert"
              className="mt-3 rounded-lg border border-red-500 bg-red-950 p-3 text-red-200"
            >
              {autostartFailure}
            </div>
          )}
        </section>
        <p className="mt-8 text-lg">
          {connected} {connected === 1 ? 'device' : 'devices'}
        </p>
      </div>
    </main>
  )
}
