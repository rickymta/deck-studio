import { invoke } from '@tauri-apps/api/core'
import { useCallback, useEffect, useRef, useState } from 'react'
import { listenerName, sourceText, type Listener, type PhoneAudio } from '../../lib/phoneAudio'
import Alert from '../Alert'
import Button from '../ui/Button'
import Card from '../ui/Card'
import Toggle from '../ui/Toggle'

const POLL_MS = 1500

export default function PhoneAudioSection({ active }: { active: boolean }) {
  const [audio, setAudio] = useState<PhoneAudio | null>(null)
  const [failure, setFailure] = useState<string | null>(null)
  const [pollFailure, setPollFailure] = useState<string | null>(null)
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
            title="Listening now"
            description="On the phone, tap the Speaker widget to hear this computer. Add the widget in Pages, under Media."
          >
            {audio.listeners.length === 0 ? (
              <p className="text-sm text-muted">Nobody is listening.</p>
            ) : (
              <>
                <p className="text-sm text-muted">{sourceText(audio)}</p>
                <ul className="mt-2 divide-y divide-line">
                  {audio.listeners.map((l) => (
                    <ListenerRow
                      key={l.id}
                      listener={l}
                      onDisconnect={() => void run(invoke('disconnect_listener', { id: l.id }))}
                      onFailure={setFailure}
                    />
                  ))}
                </ul>
              </>
            )}
          </Card>

          <Card
            title="Send one browser tab"
            description="Phones play only the tab you choose, not the rest of the computer. Works with Chrome and Edge."
          >
            <div className="flex flex-wrap items-center gap-3">
              {audio.tabShared ? (
                <>
                  <span className="text-sm">A tab is being sent.</span>
                  <Button onClick={() => void run(invoke('stop_tab'))}>Stop sending</Button>
                </>
              ) : (
                <Button
                  variant="primary"
                  disabled={!audio.supported}
                  onClick={() => void run(invoke('open_tab_page'))}
                >
                  Choose a tab in the browser
                </Button>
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
  onDisconnect,
  onFailure,
}: {
  listener: Listener
  onDisconnect: () => void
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
      <Button onClick={onDisconnect} aria-label={`Disconnect ${listenerName(listener)}`}>
        Disconnect
      </Button>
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
