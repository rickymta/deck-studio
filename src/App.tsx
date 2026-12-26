import { getVersion } from '@tauri-apps/api/app'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import Alert from './components/Alert'
import ButtonsPanel from './components/buttons/ButtonsPanel'
import PagesSection from './components/pages/PagesSection'
import AddPhoneDialog, { type AddStep } from './components/phones/AddPhoneDialog'
import PhonesSection from './components/sections/PhonesSection'
import SettingsSection from './components/sections/SettingsSection'
import TodosSection from './components/sections/TodosSection'
import type { Wanted } from './components/settings/FeatureList'
import AppShell from './components/shell/AppShell'
import Button from './components/ui/Button'
import type { DeckTarget } from './lib/deck'
import type { SectionActions, SectionId } from './lib/dirty'
import type { DevicesChanged, DeviceView } from './lib/pairing'
import { offPlugins, usePlugins, visibleSections } from './lib/plugins'
import { endpoints, type ServerInfo } from './lib/serverInfo'
import { OpenSettings, type SettingsTarget } from './lib/settingsLink'

const POLL_MS = 2000

export default function App() {
  const [info, setInfo] = useState<ServerInfo | null>(null)
  const [failure, setFailure] = useState<string | null>(null)
  const [version, setVersion] = useState<string | null>(null)
  const [devices, setDevices] = useState<DeviceView[] | null>(null)
  const [deviceFailure, setDeviceFailure] = useState<string | null>(null)
  const [now, setNow] = useState(() => Date.now())
  /** Null until the user has chosen a section. */
  const [chosen, setSection] = useState<SectionId | null>(null)
  /** Without any phone, the first thing to do is to add one. Decided once. */
  const [start, setStart] = useState<SectionId>('pages')
  const [adding, setAdding] = useState<AddStep | null>(null)
  const [wantedSettings, setWantedSettings] = useState<Wanted | null>(null)
  const [pagesActions, setPagesActions] = useState<SectionActions>({ dirty: false })
  const [buttonsDirty, setButtonsDirty] = useState(false)
  const [deckTarget, setDeckTarget] = useState<DeckTarget | null>(null)
  const { plugins, failure: pluginFailure } = usePlugins()
  const off = useMemo(() => offPlugins(plugins), [plugins])

  const sections = visibleSections(plugins)
  const has = (id: SectionId) => sections.some((s) => s.id === id)
  // The open page goes when its plugin does; the settings then say why.
  const wanted = chosen ?? start
  const section = has(wanted) ? wanted : 'settings'
  const openSettings = useCallback((target: SettingsTarget) => {
    setSection('settings')
    setWantedSettings((last) => ({ target, turn: (last?.turn ?? 0) + 1 }))
  }, [])

  const first = useRef(true)
  const refreshDevices = useCallback(() => {
    invoke<DeviceView[]>('list_devices')
      .then((next) => {
        if (first.current && next.length === 0) setStart('phones')
        first.current = false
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
    // The tray's "Add device" starts pairing in the Phones section.
    let active = true
    let unlisten: (() => void) | undefined
    void listen('tray-add-device', () => {
      setSection('phones')
      setAdding('pair')
    }).then((fn) => {
      if (active) unlisten = fn
      else fn()
    })
    return () => {
      active = false
      unlisten?.()
    }
  }, [])

  useEffect(() => {
    getVersion()
      .then(setVersion)
      .catch((e: unknown) => console.error('cannot read the app version', e))
  }, [])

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

  // Every section stays mounted while its plugin is on, so unsaved edits survive switching.
  return (
    <OpenSettings value={openSettings}>
      <AppShell
        sections={sections}
        section={section}
        onSection={setSection}
        info={{ connected: info?.connected ?? 0 }}
        actions={section === 'pages' ? pagesActions : null}
        dirty={{
          pages: pagesActions.dirty,
          buttons: buttonsDirty,
          phones: false,
          todos: false,
          settings: false,
        }}
        headerAction={
          section === 'phones' &&
          devices !== null &&
          devices.length > 0 && (
            <Button variant="primary" onClick={() => setAdding('pair')}>
              Add phone
            </Button>
          )
        }
      >
        {error && (
          <div className="mb-4">
            <Alert message={error} />
          </div>
        )}
        <div hidden={section !== 'pages'}>
          <PagesSection
            active={section === 'pages'}
            off={off}
            onActions={setPagesActions}
            onEditButtons={(target) => {
              setDeckTarget(target)
              setSection('buttons')
            }}
          />
        </div>
        <div hidden={section !== 'buttons'}>
          <ButtonsPanel onDirtyChange={setButtonsDirty} target={deckTarget} off={off} />
        </div>
        <div hidden={section !== 'phones'}>
          <PhonesSection
            active={section === 'phones'}
            plugins={plugins}
            devices={devices}
            failure={deviceFailure}
            now={now}
            onAdd={() => setAdding('app')}
            onChanged={refreshDevices}
          />
        </div>
        {has('todos') && (
          <div hidden={section !== 'todos'}>
            <TodosSection />
          </div>
        )}
        <div hidden={section !== 'settings'}>
          <SettingsSection
            port={info?.port ?? null}
            version={version}
            folder={info?.configDir ?? null}
            plugins={plugins}
            failure={pluginFailure}
            wanted={wantedSettings}
          />
        </div>
        <AddPhoneDialog
          step={adding}
          onStep={setAdding}
          devices={devices ?? []}
          addresses={info ? endpoints(info) : []}
        />
      </AppShell>
    </OpenSettings>
  )
}
