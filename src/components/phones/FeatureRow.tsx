import { useEffect, useState, type ReactNode } from 'react'
import { FEATURE_NAME, START_MS, takenOver, type FeatureId } from '../../lib/phones'
import Toggle from '../ui/Toggle'

const ASKS: Record<FeatureId, string | null> = {
  speaker: null,
  webcam: 'If the phone asks, allow DeckStudio to use its camera.',
  microphone: 'If the phone asks, allow DeckStudio to use its microphone.',
}
const ALLOW: Record<FeatureId, string> = {
  speaker: '',
  webcam: ', allow it to use the camera,',
  microphone: ', allow it to use the microphone,',
}

interface Props {
  id: FeatureId
  deviceId: string
  /** The phone does it right now. */
  on: boolean
  /** The phone that does it, when only one can. */
  source: string | null
  onStart: () => Promise<boolean>
  onStop: () => void
  /** Shown while it is on. */
  children: ReactNode
}

/** The switch of one feature of one phone. It is on once the phone has really started. */
export default function FeatureRow({ id, deviceId, on, source, onStart, onStop, children }: Props) {
  /** `before` is the phone that did it when this one was asked. */
  const [state, setState] = useState<{ before: string | null } | 'idle' | 'failed'>('idle')
  const starting = typeof state === 'object'
  if (state !== 'idle' && on) setState('idle')
  else if (starting && takenOver(state.before, source, deviceId)) setState('idle')

  useEffect(() => {
    if (!starting) return
    const timer = setTimeout(() => setState('failed'), START_MS[id])
    return () => clearTimeout(timer)
  }, [starting, id])

  return (
    <li className="grid gap-x-4 gap-y-2 py-2.5 sm:grid-cols-[9rem_minmax(0,1fr)]">
      <Toggle
        label={FEATURE_NAME[id]}
        checked={on || starting}
        disabled={starting}
        onChange={(next) => {
          if (!next) return onStop()
          setState({ before: source })
          void onStart().then((ok) => {
            if (!ok) setState('idle')
          })
        }}
      />
      <div className="min-w-0 text-sm">
        {on && children}
        {starting && !on && (
          <p role="status" className="text-muted">
            Starting… {ASKS[id]}
          </p>
        )}
        {state === 'failed' && !on && (
          <p role="status" className="text-warn">
            The phone did not start. Bring DeckStudio to the front on the phone{ALLOW[id]} and try
            again. If that does not help, install the latest phone app (Add phone → Get the phone
            app).
          </p>
        )}
      </div>
    </li>
  )
}
