import { useState } from 'react'
import type { MicrophoneState } from '../../lib/microphone'
import type { DeviceView } from '../../lib/pairing'
import {
  FEATURES,
  FEATURE_PLUGIN,
  featureStatus,
  phoneCards,
  runningState,
  type FeatureId,
  type FeatureStatus,
} from '../../lib/phones'
import type { Plugin } from '../../lib/plugins'
import { usePhoneAudio } from '../../lib/usePhoneAudio'
import { usePluginSettings } from '../../lib/usePluginSettings'
import { shownSettings, type WebcamState } from '../../lib/webcam'
import Alert from '../Alert'
import BrowserListening from '../phones/BrowserListening'
import FeatureNotice from '../phones/FeatureNotice'
import MicrophoneSettings from '../phones/MicrophoneSettings'
import PhoneCardView from '../phones/PhoneCard'
import PlaySource from '../phones/PlaySource'
import WebcamSettings from '../phones/WebcamSettings'
import Button from '../ui/Button'
import Card from '../ui/Card'
import Disclosure from '../ui/Disclosure'

interface Props {
  active: boolean
  plugins: Plugin[] | null
  /** Null until they are known. */
  devices: DeviceView[] | null
  /** Why the list of phones could not be read, if it could not. */
  failure: string | null
  now: number
  onAdd: () => void
  /** Reads the list of phones again. */
  onChanged: () => void
}

/** Every phone with what it does, and the settings they share. */
export default function PhonesSection({
  active,
  plugins,
  devices,
  failure,
  now,
  onAdd,
  onChanged,
}: Props) {
  const [problem, setProblem] = useState<string | null>(null)
  const { audio, failure: audioFailure, refresh } = usePhoneAudio(active)
  const webcam = runningState<WebcamState>('webcam', plugins)
  const microphone = runningState<MicrophoneState>('microphone', plugins)

  /** Runs a command, shows why it failed, and reads who listens again. */
  const run = async (command: Promise<unknown>) => {
    let ok = true
    try {
      await command
      setProblem(null)
    } catch (e) {
      setProblem(String(e))
      ok = false
    }
    await refresh()
    return ok
  }
  const [picture, setPicture] = usePluginSettings('webcam', webcam?.settings ?? null, run)
  const [sound, setSound] = usePluginSettings('microphone', microphone?.settings ?? null, run)

  const status = Object.fromEntries(
    FEATURES.map((id) => [id, featureStatus(id, plugins, audio)]),
  ) as Record<FeatureId, FeatureStatus>
  const ready = (id: FeatureId) => status[id].kind === 'ready'
  const notices = FEATURES.filter((id) => !['ready', 'loading'].includes(status[id].kind))
  const cards = phoneCards(devices ?? [], ready('speaker') ? audio : null, webcam, microphone)

  return (
    <div className="max-w-5xl space-y-4">
      <Alert message={problem} />
      <Alert message={failure} />
      <Alert message={audioFailure} />
      <Alert message={ready('speaker') ? (audio?.error ?? null) : null} />
      <Alert message={webcam?.camera === 'error' ? (webcam.error ?? 'The camera failed.') : null} />
      <Alert message={microphone?.error ?? null} />

      {notices.length > 0 && (
        <ul
          aria-label="Features to set up"
          className="divide-y divide-line rounded-card border border-line bg-card px-5"
        >
          {notices.map((id) => (
            <FeatureNotice
              key={id}
              id={id}
              status={status[id]}
              plugin={plugins?.find((p) => p.id === FEATURE_PLUGIN[id])}
              run={run}
            />
          ))}
        </ul>
      )}

      {cards.map((card) => (
        <PhoneCardView
          key={card.deviceId}
          card={card}
          status={status}
          webcam={webcam}
          microphone={microphone}
          sound={sound}
          onSound={setSound}
          now={now}
          run={run}
          onChanged={onChanged}
        />
      ))}
      {devices && cards.length === 0 && (
        <Card title="No phones yet">
          <p className="text-sm text-muted">
            Install the DeckStudio app on an Android phone and pair it with this computer.
          </p>
          <Button className="mt-3" variant="primary" onClick={onAdd}>
            Add phone
          </Button>
        </Card>
      )}

      {ready('webcam') && webcam && picture && (
        <Disclosure title="Webcam settings">
          <WebcamSettings
            settings={shownSettings(picture, webcam.source)}
            onChange={setPicture}
            run={run}
          />
        </Disclosure>
      )}
      {(ready('microphone') || status.microphone.kind === 'needsCable') && microphone && sound && (
        <Disclosure title="Microphone settings">
          <MicrophoneSettings state={microphone} settings={sound} onChange={setSound} />
        </Disclosure>
      )}
      {ready('speaker') && audio && (
        <>
          <Disclosure title="What phones play">
            <PlaySource audio={audio} run={run} />
          </Disclosure>
          <Disclosure title="Listen without the app">
            <BrowserListening audio={audio} run={run} />
          </Disclosure>
        </>
      )}
    </div>
  )
}
