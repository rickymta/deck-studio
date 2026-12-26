import { useEffect, useState } from 'react'
import type { DeviceView } from '../../lib/pairing'
import {
  frameRateOptions,
  phones,
  receivedText,
  resolutionOptions,
  resolutionValue,
  shownSettings,
  withResolution,
  type WebcamSettings,
  type WebcamState,
} from '../../lib/webcam'
import { previewAuto, setPreviewAuto, showPreview } from '../../lib/webcamPreview'
import Alert from '../Alert'
import Button from '../ui/Button'
import Card from '../ui/Card'
import Field from '../ui/Field'
import Pill from '../ui/Pill'
import Select from '../ui/Select'
import Toggle from '../ui/Toggle'

/** The user may have to allow the camera on the phone first. */
const START_MS = 20_000

const FACING = [
  { value: 'back', label: 'Back camera' },
  { value: 'front', label: 'Front camera' },
]

interface Props {
  /** The last state of the plugin; null while it starts. */
  state: WebcamState | null
  /** The paired phones. */
  devices: DeviceView[]
  /** Calls a method of the plugin; fails with a sentence for the user. */
  call: (method: 'start' | 'stop' | 'settings', params: object) => Promise<unknown>
}

export default function WebcamSection({ state, devices, call }: Props) {
  const [failure, setFailure] = useState<string | null>(null)
  /** What the user chose: only the camera can also be changed elsewhere, on the phone. */
  const [edit, setEdit] = useState<WebcamSettings | null>(null)

  /** Null until it is known. */
  const [auto, setAuto] = useState<boolean | null>(null)
  useEffect(() => {
    previewAuto()
      .then(setAuto)
      .catch((e: unknown) => setFailure(String(e)))
  }, [])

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

  if (!state) return <p className="text-sm text-muted">Starting the webcam…</p>

  const settings = shownSettings(edit ?? state.settings, state.source)
  const change = (next: WebcamSettings) => {
    setEdit(next)
    void run(call('settings', next)).then((ok) => {
      if (!ok) setEdit(null)
    })
  }
  const choices = phones(devices, state.source)

  return (
    <div className="space-y-4">
      <Alert message={failure} />
      <Alert message={state.camera === 'error' ? (state.error ?? 'The camera failed.') : null} />

      <Card
        title="Phones"
        description="Use the camera of a phone as the webcam of this computer. In your video program, choose the camera “DeckStudio Webcam”."
      >
        {state.camera === 'ready' && (
          <Pill dot={state.inUse}>
            {state.inUse ? 'A program is using the camera' : 'No program is using the camera'}
          </Pill>
        )}
        {choices.length === 0 ? (
          <p className="mt-3 text-sm text-muted">
            No phone is connected. Open DeckStudio on the phone.
          </p>
        ) : (
          <ul className="mt-2 divide-y divide-line">
            {choices.map((phone) =>
              phone.deviceId === state.source?.deviceId ? (
                <li key={phone.deviceId} className="flex flex-wrap items-center gap-3 py-2">
                  <span className="min-w-0 flex-1">
                    <span className="block truncate">{phone.name}</span>
                    <span className="block text-sm text-muted tabular-nums">
                      {receivedText(state.source)}
                    </span>
                  </span>
                  <Button onClick={() => void run(showPreview())}>Show preview</Button>
                  <Button onClick={() => void run(call('stop', {}))}>Stop</Button>
                </li>
              ) : (
                <PhoneRow
                  key={phone.deviceId}
                  name={phone.name}
                  onStart={() => run(call('start', { deviceId: phone.deviceId }))}
                />
              ),
            )}
          </ul>
        )}
        <div className="mt-3">
          <Toggle
            label="Open the preview when the camera starts"
            checked={auto ?? true}
            disabled={auto === null}
            onChange={(on) => {
              setAuto(on)
              void run(setPreviewAuto(on)).then((ok) => {
                if (!ok) setAuto(!on)
              })
            }}
          />
        </div>
      </Card>

      <Card
        title="Picture"
        description="A phone that cannot do this sends the nearest it can. Larger pictures need a better Wi-Fi connection."
      >
        <div className="flex flex-wrap gap-4">
          <Field label="Camera">
            <Select
              value={settings.facing}
              options={FACING}
              onChange={(facing) =>
                change({ ...settings, facing: facing === 'front' ? 'front' : 'back' })
              }
            />
          </Field>
          <Field label="Resolution">
            <Select
              value={resolutionValue(settings)}
              options={resolutionOptions(settings)}
              onChange={(value) => change(withResolution(settings, value))}
            />
          </Field>
          <Field label="Frame rate">
            <Select
              value={String(settings.fps)}
              options={frameRateOptions(settings)}
              onChange={(fps) => change({ ...settings, fps: Number(fps) })}
            />
          </Field>
        </div>
        <div className="mt-4">
          <Toggle
            label="Mirror the picture"
            checked={settings.mirror}
            onChange={(mirror) => change({ ...settings, mirror })}
          />
        </div>
      </Card>
    </div>
  )
}

/** A connected phone that does not send. It becomes the source once it has started. */
function PhoneRow({ name, onStart }: { name: string; onStart: () => Promise<boolean> }) {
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
        disabled={state === 'starting'}
        onClick={() => {
          setState('starting')
          void onStart().then((ok) => {
            if (!ok) setState('idle')
          })
        }}
      >
        {state === 'starting' ? 'Starting…' : 'Use as webcam'}
      </Button>
      {state === 'starting' && (
        <p className="w-full text-sm text-muted" role="status">
          If the phone asks, allow DeckStudio to use its camera.
        </p>
      )}
      {state === 'failed' && (
        <p className="w-full text-sm text-warn" role="status">
          The phone did not start. Bring DeckStudio to the front on the phone, allow it to use the
          camera, and try again. If that does not help, install the latest phone app (Devices → Get
          the phone app).
        </p>
      )}
    </li>
  )
}
