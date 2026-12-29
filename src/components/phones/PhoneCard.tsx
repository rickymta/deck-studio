import { invoke } from '@tauri-apps/api/core'
import { useRef, useState } from 'react'
import { recordingName, type MicrophoneSettings, type MicrophoneState } from '../../lib/microphone'
import {
  cancelRevoke,
  confirmRevoke,
  formatLastSeen,
  requestRevoke,
  type PendingRevoke,
} from '../../lib/pairing'
import { isBusy, type FeatureId, type FeatureStatus, type PhoneCard } from '../../lib/phones'
import { pluginCall } from '../../lib/plugins'
import { receivedText, type WebcamState } from '../../lib/webcam'
import { showPreview } from '../../lib/webcamPreview'
import Button from '../ui/Button'
import Menu from '../ui/Menu'
import Toggle from '../ui/Toggle'
import FeatureRow from './FeatureRow'

/** Runs a command and shows why it failed; tells whether it worked. */
export type Run = (command: Promise<unknown>) => Promise<boolean>

interface Props {
  card: PhoneCard
  status: Record<FeatureId, FeatureStatus>
  webcam: WebcamState | null
  microphone: MicrophoneState | null
  /** The settings of the microphone as the user last chose them. */
  sound: MicrophoneSettings | null
  onSound: (next: MicrophoneSettings) => void
  now: number
  run: Run
  /** Reads the list of phones again. */
  onChanged: () => void
}

export default function PhoneCardView({
  card,
  status,
  webcam,
  microphone,
  sound,
  onSound,
  now,
  run,
  onChanged,
}: Props) {
  const [pending, setPending] = useState<PendingRevoke>(null)
  const { deviceId, name } = card
  const busy = isBusy(card)
  // What a phone does stays in sight, even if the feature could not be started now.
  const shows = (id: FeatureId, on: boolean) => busy && (on || status[id].kind === 'ready')

  const unpair = () => {
    const step = confirmRevoke(pending, deviceId)
    setPending(step.pending)
    if (step.revoke) void run(invoke<boolean>('revoke_device', { deviceId })).then(onChanged)
  }
  return (
    <section aria-label={name} className="rounded-card border border-line bg-card px-5 py-3">
      <div className="flex min-h-9 flex-wrap items-center gap-3">
        <span
          aria-hidden
          className={`h-2.5 w-2.5 rounded-full ${card.connected ? 'bg-green-500' : 'bg-muted/50'}`}
        />
        <h2 className="min-w-0 truncate font-semibold">{name}</h2>
        <span className="flex-1 text-sm text-muted">
          {card.connected ? 'Connected' : `Last seen: ${formatLastSeen(card.lastSeen, now)}`}
        </span>
        {pending === deviceId ? (
          <span
            role="group"
            aria-label={`Confirm unpair ${name}`}
            className="flex flex-wrap items-center gap-2"
          >
            <span className="text-sm">Unpair {name}? This phone will need to pair again.</span>
            <Button onClick={unpair} variant="danger">
              Unpair
            </Button>
            <Button autoFocus onClick={() => setPending(cancelRevoke())}>
              Cancel
            </Button>
          </span>
        ) : (
          card.paired && (
            <Menu
              label={`More for ${name}`}
              items={[
                {
                  label: 'Unpair…',
                  danger: true,
                  onSelect: () => setPending(requestRevoke(pending, deviceId)),
                },
              ]}
            >
              ⋯
            </Menu>
          )
        )}
      </div>
      {busy && (
        <ul className="divide-y divide-line">
          {shows('speaker', card.speaker !== null) && (
            <FeatureRow
              id="speaker"
              deviceId={deviceId}
              on={card.speaker !== null}
              source={null}
              onStart={() => run(invoke('play_on_phone', { deviceId }))}
              onStop={() =>
                void run(invoke('disconnect_listener', { id: card.speaker?.listenerId }))
              }
            >
              {card.speaker && (
                <VolumeSlider
                  deviceId={deviceId}
                  name={name}
                  volume={card.speaker.volume}
                  run={run}
                />
              )}
            </FeatureRow>
          )}
          {shows('webcam', card.webcam) && (
            <FeatureRow
              id="webcam"
              deviceId={deviceId}
              on={card.webcam}
              source={webcam?.source?.deviceId ?? null}
              onStart={() => run(pluginCall('webcam', 'start', { deviceId }))}
              onStop={() => void run(pluginCall('webcam', 'stop'))}
            >
              {webcam?.source && (
                <>
                  <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
                    <span className="min-w-0 flex-1 text-muted tabular-nums">
                      {receivedText(webcam.source)}
                      {' · '}
                      {webcam.inUse ? 'a program is using it' : 'no program is using it'}
                    </span>
                    <Button onClick={() => void run(showPreview())}>Show preview</Button>
                  </div>
                  <p className="mt-1">
                    In Zoom, Lark, Zalo and other programs, choose the camera{' '}
                    <strong className="font-semibold">“DeckStudio Webcam”</strong>.
                  </p>
                </>
              )}
            </FeatureRow>
          )}
          {shows('microphone', card.microphone) && (
            <FeatureRow
              id="microphone"
              deviceId={deviceId}
              on={card.microphone}
              source={microphone?.source?.deviceId ?? null}
              onStart={() => run(pluginCall('microphone', 'start', { deviceId }))}
              onStop={() => void run(pluginCall('microphone', 'stop'))}
            >
              {microphone && sound && (
                <>
                  <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
                    <Level value={microphone.level} />
                    <Toggle
                      label="Mute"
                      checked={sound.muted}
                      onChange={(muted) => onSound({ ...sound, muted })}
                    />
                  </div>
                  {microphone.soundStudio && (
                    <p className="mt-1">
                      SoundStudio plays this phone in your headphones, apart from the music.
                      {!microphone.output &&
                        ' Other programs do not hear it. For calls at the same time, install a second virtual cable, such as VB-CABLE A+B, and choose it under Microphone settings. That needs SoundStudio 0.0.4 or later.'}
                    </p>
                  )}
                  {microphone.output?.virtual && (
                    <p className="mt-1">
                      In Zoom, Lark, Zalo and other programs, choose the microphone{' '}
                      <strong className="font-semibold">
                        “{recordingName(microphone.output)}”
                      </strong>
                      .
                    </p>
                  )}
                </>
              )}
            </FeatureRow>
          )}
        </ul>
      )}
    </section>
  )
}

function VolumeSlider({
  deviceId,
  name,
  volume,
  run,
}: {
  deviceId: string
  name: string
  volume: number
  run: Run
}) {
  /** What the user moved it to: nothing else changes it while this phone listens. */
  const [edit, setEdit] = useState<number | null>(null)
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined)
  const pct = edit ?? volume

  const change = (next: number) => {
    setEdit(next)
    clearTimeout(timer.current)
    timer.current = setTimeout(() => {
      void run(invoke('set_speaker_volume', { deviceId, pct: next })).then((ok) => {
        if (!ok) setEdit(null)
      })
    }, 80)
  }
  return (
    <label className="flex w-fit items-center gap-2 text-muted">
      <input
        type="range"
        min={0}
        max={100}
        value={pct}
        aria-label={`Volume of ${name}`}
        onChange={(e) => change(Number(e.target.value))}
        className="w-48 accent-accent"
      />
      <span className="w-10 text-right tabular-nums">{pct}%</span>
    </label>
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
      className="h-2 w-48 overflow-hidden rounded-full bg-line"
    >
      <span
        className={`block h-full rounded-full transition-[width] duration-100 ${value >= 98 ? 'bg-warn' : 'bg-accent'}`}
        style={{ width: `${value}%` }}
      />
    </span>
  )
}
