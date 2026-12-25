import { invoke } from '@tauri-apps/api/core'
import { useCallback, useEffect, useRef, useState } from 'react'
import {
  BROWSER_NAME,
  browsersNote,
  listenerName,
  sourceText,
  type IdlePhone,
  type Listener,
  type PhoneAudio,
  type TabBrowser,
} from '../../lib/phoneAudio'
import Alert from '../Alert'
import Button from '../ui/Button'
import Card from '../ui/Card'
import Toggle from '../ui/Toggle'

const POLL_MS = 1500
/** A phone that has not started by then will not. */
const START_MS = 8000

export default function PhoneAudioSection({ active }: { active: boolean }) {
  const [audio, setAudio] = useState<PhoneAudio | null>(null)
  const [failure, setFailure] = useState<string | null>(null)
  const [pollFailure, setPollFailure] = useState<string | null>(null)
  const [browsers, setBrowsers] = useState<TabBrowser[]>([])
  const mounted = useRef(true)

  const refresh = useCallback(
    () =>
      invoke<PhoneAudio>('phone_audio')
        .then((next) => {
          if (!mounted.current) return
          setAudio(next)
          setPollFailure(null)
        })
        .catch((e: unknown) => {
          if (mounted.current) setPollFailure(String(e))
        }),
    [],
  )

  useEffect(() => {
    mounted.current = true
    return () => {
      mounted.current = false
    }
  }, [])

  useEffect(() => {
    if (!active) return
    void refresh()
    // Without the list the default browser is offered.
    invoke<TabBrowser[]>('tab_browsers')
      .then((found) => mounted.current && setBrowsers(found))
      .catch(() => {})
    const timer = setInterval(() => void refresh(), POLL_MS)
    return () => clearInterval(timer)
  }, [active, refresh])

  /** Runs a command, shows why it failed, and reads the new state. */
  const run = async (command: Promise<unknown>) => {
    try {
      await command
      setFailure(null)
    } catch (e) {
      setFailure(String(e))
    }
    await refresh()
  }

  return (
    <div className="space-y-4">
      <Alert message={failure ?? pollFailure ?? audio?.error ?? null} />
      {audio && !audio.supported && (
        <Alert message="This computer cannot send its sound yet: the phone speaker works on Windows only." />
      )}
      {audio && (
        <>
          <Card
            title="Phones"
            description="Play the sound of this computer on a phone that has DeckStudio open. The Speaker widget on the phone does the same: add it in Pages, under Media."
          >
            {audio.listeners.length === 0 && audio.idlePhones.length === 0 ? (
              <p className="text-sm text-muted">
                No phone is connected. Open DeckStudio on the phone.
              </p>
            ) : (
              <>
                <p className="text-sm text-muted">
                  {audio.listeners.length > 0 ? sourceText(audio) : 'No phone is playing.'}
                </p>
                <ul className="mt-2 divide-y divide-line">
                  {audio.listeners.map((l) => (
                    <ListenerRow
                      key={l.id}
                      listener={l}
                      onStop={() => void run(invoke('disconnect_listener', { id: l.id }))}
                      onFailure={setFailure}
                    />
                  ))}
                  {audio.idlePhones.map((p) => (
                    <IdlePhoneRow
                      key={p.deviceId}
                      phone={p}
                      disabled={!audio.supported}
                      onPlay={() => run(invoke('play_on_phone', { deviceId: p.deviceId }))}
                    />
                  ))}
                </ul>
              </>
            )}
          </Card>

          <Card
            title="Send one browser tab"
            description="Phones play only the tab you choose, not the rest of the computer. Pick the browser the tab is in."
          >
            <div className="flex flex-wrap items-center gap-3">
              {audio.tabShared ? (
                <>
                  <span className="text-sm">A tab is being sent.</span>
                  <Button onClick={() => void run(invoke('stop_tab'))}>Stop sending</Button>
                  {audio.listeners.length === 0 && (
                    <span className="text-sm text-warn">
                      No phone is playing it yet. Click “Play on phone” above.
                    </span>
                  )}
                </>
              ) : (
                <>
                  {browsers.map((b) => (
                    <Button
                      key={b.id}
                      variant={b.sharesTabSound ? 'primary' : undefined}
                      disabled={!audio.supported || !b.sharesTabSound}
                      onClick={() => void run(invoke('open_tab_page', { browser: b.id }))}
                    >
                      Open in {BROWSER_NAME[b.id]}
                    </Button>
                  ))}
                  {!browsers.some((b) => b.sharesTabSound) && (
                    <Button
                      variant="primary"
                      disabled={!audio.supported}
                      onClick={() => void run(invoke('open_tab_page', { browser: null }))}
                    >
                      Open in the default browser
                    </Button>
                  )}
                  {browsersNote(browsers) && (
                    <span className="text-sm text-muted">{browsersNote(browsers)}</span>
                  )}
                </>
              )}
            </div>
          </Card>

          <BrowserCard audio={audio} run={run} />
        </>
      )}
    </div>
  )
}

function ListenerRow({
  listener,
  onStop,
  onFailure,
}: {
  listener: Listener
  onStop: () => void
  onFailure: (message: string | null) => void
}) {
  return (
    <li className="flex flex-wrap items-center gap-3 py-2">
      <span className="min-w-0 flex-1 truncate">{listenerName(listener)}</span>
      {listener.kind === 'phone' && (
        <VolumeSlider
          deviceId={listener.deviceId}
          name={listener.name}
          volume={listener.volume}
          onFailure={onFailure}
        />
      )}
      <Button onClick={onStop} aria-label={`Stop playing on ${listenerName(listener)}`}>
        Stop
      </Button>
    </li>
  )
}

function IdlePhoneRow({
  phone,
  disabled,
  onPlay,
}: {
  phone: IdlePhone
  disabled: boolean
  onPlay: () => Promise<void>
}) {
  const [state, setState] = useState<'idle' | 'starting' | 'failed'>('idle')

  // The row goes away once the phone plays.
  useEffect(() => {
    if (state !== 'starting') return
    const timer = setTimeout(() => setState('failed'), START_MS)
    return () => clearTimeout(timer)
  }, [state])

  return (
    <li className="flex flex-wrap items-center gap-3 py-2">
      <span className="min-w-0 flex-1 truncate">{phone.name}</span>
      <Button
        variant="primary"
        disabled={disabled || state === 'starting'}
        onClick={() => {
          setState('starting')
          void onPlay()
        }}
      >
        {state === 'starting' ? 'Starting…' : 'Play on phone'}
      </Button>
      {state === 'failed' && (
        <p className="w-full text-sm text-warn" role="status">
          The phone did not start. Bring DeckStudio to the front on the phone and try again. If that
          does not help, install the latest phone app (Devices → Get the phone app).
        </p>
      )}
    </li>
  )
}

function VolumeSlider({
  deviceId,
  name,
  volume,
  onFailure,
}: {
  deviceId: string
  name: string
  volume: number
  onFailure: (message: string | null) => void
}) {
  /** What the user moved it to: nothing else changes it while this phone listens. */
  const [edit, setEdit] = useState<number | null>(null)
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined)
  const pct = edit ?? volume

  const change = (next: number) => {
    setEdit(next)
    clearTimeout(timer.current)
    timer.current = setTimeout(() => {
      invoke('set_speaker_volume', { deviceId, pct: next })
        .then(() => onFailure(null))
        .catch((e: unknown) => {
          setEdit(null)
          onFailure(String(e))
        })
    }, 80)
  }

  return (
    <label className="flex items-center gap-2 text-sm text-muted">
      <input
        type="range"
        min={0}
        max={100}
        value={pct}
        aria-label={`Volume of ${name}`}
        onChange={(e) => change(Number(e.target.value))}
        className="w-40 accent-accent"
      />
      <span className="w-10 text-right tabular-nums">{pct}%</span>
    </label>
  )
}

function BrowserCard({
  audio,
  run,
}: {
  audio: PhoneAudio
  run: (command: Promise<unknown>) => Promise<void>
}) {
  const link = audio.browser
  return (
    <Card
      title="Listen in a browser"
      description="Any device on your network can listen with this link, without the app. The sound is not encrypted: use it on your home network only."
    >
      <Toggle
        label="Allow listening in a browser"
        checked={link !== null}
        disabled={!audio.supported}
        onChange={(on) => void run(invoke('set_browser_listening', { on }))}
      />
      {link && link.urls.length === 0 && (
        <p className="mt-3 text-sm text-muted">No network address found.</p>
      )}
      {link && link.urls.length > 0 && (
        <div className="mt-4 flex flex-wrap items-center gap-5">
          {/* Safe: the SVG is generated by our own Rust backend (qrcode crate), never user input. */}
          <div
            className="size-40 rounded-lg bg-white p-1 [&>svg]:h-full [&>svg]:w-full"
            role="img"
            aria-label="QR code of the listening link"
            dangerouslySetInnerHTML={{ __html: link.qrSvg ?? '' }}
          />
          <div className="min-w-0 flex-1">
            <ul className="space-y-1 font-mono text-sm">
              {link.urls.map((url) => (
                <li key={url} className="break-all select-all">
                  {url}
                </li>
              ))}
            </ul>
            <p className="mt-3 text-sm text-muted">
              Anyone with the link can listen. A new link disconnects every browser.
            </p>
            <Button className="mt-2" onClick={() => void run(invoke('new_browser_link'))}>
              New link
            </Button>
          </div>
        </div>
      )}
    </Card>
  )
}
