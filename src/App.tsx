import { getVersion } from '@tauri-apps/api/app'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { useCallback, useEffect, useMemo, useState } from 'react'
import Alert from './components/Alert'
import ButtonsPanel from './components/buttons/ButtonsPanel'
import PagesSection from './components/pages/PagesSection'
import DevicesSection from './components/sections/DevicesSection'
import GeneralSection from './components/sections/GeneralSection'
import PhoneAudioSection from './components/sections/PhoneAudioSection'
import PlannerSection from './components/sections/PlannerSection'
import PluginsSection from './components/sections/PluginsSection'
import MicrophonePage from './components/sections/MicrophonePage'
import WebcamPage from './components/sections/WebcamPage'
import AppShell from './components/shell/AppShell'
import type { DeckTarget } from './lib/deck'
import type { SectionActions, SectionId } from './lib/dirty'
import type { DevicesChanged, DeviceView } from './lib/pairing'
import { offPlugins, usePlugins, visibleSections } from './lib/plugins'
import type { ServerInfo } from './lib/serverInfo'

const POLL_MS = 2000

export default function App() {
  const [info, setInfo] = useState<ServerInfo | null>(null)
  const [failure, setFailure] = useState<string | null>(null)
  const [version, setVersion] = useState<string | null>(null)
  const [devices, setDevices] = useState<DeviceView[]>([])
  const [deviceFailure, setDeviceFailure] = useState<string | null>(null)
  const [now, setNow] = useState(() => Date.now())
  const [wanted, setSection] = useState<SectionId>('pages')
  const [pagesActions, setPagesActions] = useState<SectionActions>({ dirty: false })
  const [buttonsDirty, setButtonsDirty] = useState(false)
  const [deckTarget, setDeckTarget] = useState<DeckTarget | null>(null)
  const { plugins, failure: pluginFailure } = usePlugins()
  const off = useMemo(() => offPlugins(plugins), [plugins])
  const webcam = plugins?.find((p) => p.id === 'webcam')
  const microphone = plugins?.find((p) => p.id === 'microphone')

  const sections = visibleSections(plugins)
  const has = (id: SectionId) => sections.some((s) => s.id === id)
  // The open page goes when its plugin does; the list of plugins then says why.
  const section = has(wanted) ? wanted : 'plugins'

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
    // The tray's "Add device" starts pairing in the Devices section: bring it to the front.
    let active = true
    let unlisten: (() => void) | undefined
    void listen('tray-add-device', () => setSection('devices')).then((fn) => {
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
    <AppShell
      sections={sections}
      section={section}
      onSection={setSection}
      info={{ version, connected: info?.connected ?? 0 }}
      actions={section === 'pages' ? pagesActions : null}
      dirty={{
        pages: pagesActions.dirty,
        buttons: buttonsDirty,
        planner: false,
        devices: false,
        audio: false,
        webcam: false,
        microphone: false,
        plugins: false,
        general: false,
      }}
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
      {has('planner') && (
        <div hidden={section !== 'planner'}>
          <PlannerSection off={off} />
        </div>
      )}
      <div hidden={section !== 'devices'}>
        <DevicesSection
          info={info}
          devices={devices}
          failure={deviceFailure}
          now={now}
          onChanged={refreshDevices}
        />
      </div>
      {has('audio') && (
        <div hidden={section !== 'audio'}>
          <PhoneAudioSection active={section === 'audio'} />
        </div>
      )}
      {has('webcam') && webcam && (
        <div hidden={section !== 'webcam'}>
          <WebcamPage plugin={webcam} devices={devices} />
        </div>
      )}
      {has('microphone') && microphone && (
        <div hidden={section !== 'microphone'}>
          <MicrophonePage plugin={microphone} devices={devices} />
        </div>
      )}
      <div hidden={section !== 'plugins'}>
        <PluginsSection plugins={plugins} failure={pluginFailure} />
      </div>
      <div hidden={section !== 'general'}>
        <GeneralSection
          port={info?.port ?? null}
          version={version}
          folder={info?.configDir ?? null}
        />
      </div>
    </AppShell>
  )
}
