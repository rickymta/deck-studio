import { useEffect, useRef, useState } from 'react'
import {
  MAX_GAIN,
  VB_CABLE_URL,
  needsCable,
  outputOptions,
  phones,
  recordingName,
  type MicrophoneSettings,
  type MicrophoneState,
} from '../../lib/microphone'
import type { DeviceView } from '../../lib/pairing'
import Alert from '../Alert'
import Button from '../ui/Button'
import Card from '../ui/Card'
import Field from '../ui/Field'
import Select from '../ui/Select'
import Toggle from '../ui/Toggle'

/** The user may have to allow the microphone on the phone first. */
const START_MS = 20_000
/** While a slider moves, the settings are sent this often at most. */
const SETTINGS_MS = 80

interface Props {
  /** The last state of the plugin; null while it starts. */
  state: MicrophoneState | null
  /** The paired phones. */
  devices: DeviceView[]
  /** Calls a method of the plugin; fails with a sentence for the user. */
  call: (method: 'start' | 'stop' | 'settings', params: object) => Promise<unknown>
  /** Opens a web page in the browser of the user; fails with a sentence for the user. */
  openLink: (url: string) => Promise<unknown>
}

export default function MicrophoneSection({ state, devices, call, openLink }: Props) {
  const [failure, setFailure] = useState<string | null>(null)
  /** What the user chose: nothing else changes the settings while this page is there. */
  const [edit, setEdit] = useState<MicrophoneSettings | null>(null)
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined)

  const run = async (command: Promise<unknown>) => {
    try {
      await command
      setFailure(null)
      return true
    } catch (e) {
      setFailure(String(e))
      return false
    }
  }

  if (!state) return <p className="text-sm text-muted">Starting the microphone…</p>

  const settings = edit ?? state.settings
  const change = (next: MicrophoneSettings) => {
    setEdit(next)
    clearTimeout(timer.current)
    timer.current = setTimeout(() => {
      void run(call('settings', next)).then((ok) => {
        if (!ok) setEdit(null)
      })
    }, SETTINGS_MS)
  }
  const choices = phones(devices, state.source)

  return (
    <div className="space-y-4">
      <Alert message={failure} />
      <Alert message={state.error} />

      {needsCable(state) && (
        <Card
          title="Install VB-CABLE first"
          description="Other programs can only record a phone through a virtual cable, and this computer has none."
        >
          <p className="text-sm">
            VB-CABLE is a free program made by VB-Audio, not by DeckStudio. Download it from their
            page, unzip it, run the setup as administrator, and restart the computer if it asks.
            This page notices it by itself.
          </p>
          <p className="mt-2 text-sm text-muted">
            If you hear nothing from the computer after that, Windows has switched to the cable:
            choose your speakers again in the sound settings of Windows.
          </p>
          <Button
            className="mt-3"
            variant="primary"
            onClick={() => void run(openLink(VB_CABLE_URL))}
          >
            Open the VB-CABLE page
          </Button>
        </Card>
      )}

      <Card title="Phones" description="Use a phone as the microphone of this computer.">
        {state.soundStudio && (
          <p className="text-sm">
            SoundStudio plays this phone in your headphones, apart from the music. Other programs do
            not hear it until you deselect the phone under “Xuyên âm” there.
          </p>
        )}
        {!state.soundStudio && state.output?.virtual && (
          <p className="text-sm">
            In your other programs, choose the microphone{' '}
            <strong className="font-semibold">“{recordingName(state.output)}”</strong>.
          </p>
        )}
        {choices.length === 0 ? (
          <p className="mt-2 text-sm text-muted">
            No phone is connected. Open DeckStudio on the phone.
          </p>
        ) : (
          <ul className="mt-2 divide-y divide-line">
            {choices.map((phone) =>
              phone.deviceId === state.source?.deviceId ? (
                <li key={phone.deviceId} className="flex flex-wrap items-center gap-3 py-2">
                  <span className="min-w-0 flex-1 truncate">{phone.name}</span>
                  <Level value={state.level} />
                  <Button onClick={() => void run(call('stop', {}))}>Stop</Button>
                </li>
              ) : (
                <PhoneRow
                  key={phone.deviceId}
                  name={phone.name}
                  disabled={state.output === null}
                  onStart={() => run(call('start', { deviceId: phone.deviceId }))}
                />
              ),
            )}
          </ul>
        )}
      </Card>

      <Card title="Sound">
        <div className="space-y-4">
          <Toggle
            label="Mute"
            checked={settings.muted}
            onChange={(muted) => change({ ...settings, muted })}
          />
          <label className="flex w-fit flex-wrap items-center gap-3 text-sm">
            Volume
            <input
              type="range"
              min={0}
              max={MAX_GAIN}
              step={5}
              value={settings.gain}
              onChange={(e) => change({ ...settings, gain: Number(e.target.value) })}
              className="w-56 accent-accent"
            />
            <span className="w-12 text-right text-muted tabular-nums">{settings.gain}%</span>
          </label>
          <Toggle
            label="Reduce background noise"
            checked={settings.noiseSuppression}
            onChange={(noiseSuppression) => change({ ...settings, noiseSuppression })}
          />
          <Field label="Play into">
            <Select
              value={settings.output ?? ''}
              options={outputOptions({ ...state, settings })}
              onChange={(id) => change({ ...settings, output: id === '' ? null : id })}
              className="max-w-full"
            />
          </Field>
          {state.output && !state.output.virtual && (
            <p className="text-sm text-warn">
              This does not look like a virtual cable. Other programs may not be able to record it,
              and a phone that hears itself from a speaker makes a loud howl.
            </p>
          )}
        </div>
      </Card>
    </div>
  )
}

/** How loud the phone is right now. */
function Level({ value }: { value: number }) {
  return (
    <span
      role="meter"
      aria-label="Microphone level"
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={value}
      className="h-2 w-40 overflow-hidden rounded-full bg-line"
    >
      <span
        className={`block h-full rounded-full transition-[width] duration-100 ${value >= 98 ? 'bg-warn' : 'bg-accent'}`}
        style={{ width: `${value}%` }}
      />
    </span>
  )
}

/** A connected phone that does not send. It becomes the source once it has started. */
function PhoneRow({
  name,
  disabled,
  onStart,
}: {
  name: string
  disabled: boolean
  onStart: () => Promise<boolean>
}) {
  const [state, setState] = useState<'idle' | 'starting' | 'failed'>('idle')

  useEffect(() => {
    if (state !== 'starting') return
    const timer = setTimeout(() => setState('failed'), START_MS)
    return () => clearTimeout(timer)
  }, [state])

  return (
    <li className="flex flex-wrap items-center gap-3 py-2">
      <span className="min-w-0 flex-1 truncate">{name}</span>
      <Button
        variant="primary"
        disabled={disabled || state === 'starting'}
        onClick={() => {
          setState('starting')
          void onStart().then((ok) => {
            if (!ok) setState('idle')
          })
        }}
      >
        {state === 'starting' ? 'Starting…' : 'Use as microphone'}
      </Button>
      {state === 'starting' && (
        <p className="w-full text-sm text-muted" role="status">
          If the phone asks, allow DeckStudio to use its microphone.
        </p>
      )}
      {state === 'failed' && (
        <p className="w-full text-sm text-warn" role="status">
          The phone did not start. Bring DeckStudio to the front on the phone, allow it to use the
          microphone, and try again. If that does not help, install the latest phone app (Devices →
          Get the phone app).
        </p>
      )}
    </li>
  )
}
