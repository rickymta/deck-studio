import { useState, type ReactNode } from 'react'
import { VB_CABLE_URL } from '../../lib/microphone'
import { FEATURE_NAME, type FeatureId, type FeatureStatus } from '../../lib/phones'
import { enablePlugin, installPlugin, openLink, type Plugin } from '../../lib/plugins'
import Alert from '../Alert'
import Button from '../ui/Button'
import type { Run } from './PhoneCard'

interface Props {
  id: FeatureId
  status: FeatureStatus
  /** The plugin behind the feature. */
  plugin: Plugin | undefined
  run: Run
}

/** One line on what keeps phones from doing this, with the button that helps. */
export default function FeatureNotice({ id, status, plugin, run }: Props) {
  const [busy, setBusy] = useState(false)
  const name = FEATURE_NAME[id]
  const act = (command: Promise<unknown>) => {
    setBusy(true)
    void run(command).finally(() => setBusy(false))
  }
  const line = (text: ReactNode, button?: ReactNode) => (
    <li className="py-3">
      <div className="flex flex-wrap items-center gap-3">
        <p className="min-w-0 flex-1 text-sm">
          <strong className="font-semibold">{name}</strong>{' '}
          <span className="text-muted">{text}</span>
        </p>
        {button}
      </div>
      {status.kind === 'failed' && <Alert message={status.reason} />}
      {status.kind === 'notInstalled' && <Alert message={plugin?.error ?? null} />}
    </li>
  )
  switch (status.kind) {
    case 'ready':
    case 'loading':
      return null
    case 'starting':
      return line('is starting…')
    case 'unsupported':
      return line(status.reason)
    case 'installing':
      return line(
        'Installing… Windows may ask whether to allow changes. If nothing seems to happen, look for a blinking icon in the taskbar.',
      )
    case 'notInstalled':
      return line(
        plugin?.description,
        <Button
          variant="primary"
          aria-label={`Install ${name}`}
          disabled={busy}
          onClick={() => plugin && act(installPlugin(plugin.id))}
        >
          Install
        </Button>,
      )
    case 'off':
      return line(
        'is turned off.',
        <Button
          aria-label={`Turn on ${name}`}
          disabled={busy}
          onClick={() => plugin && act(enablePlugin(plugin.id, true))}
        >
          Turn on
        </Button>,
      )
    case 'failed':
      return line(
        'does not work.',
        <Button
          aria-label={`Try again: ${name}`}
          disabled={busy}
          onClick={() => plugin && act(enablePlugin(plugin.id, true))}
        >
          Try again
        </Button>,
      )
    case 'needsCable':
      return line(
        <>
          needs VB-CABLE: other programs can only record a phone through a virtual cable, and this
          computer has none. It is a free program by VB-Audio, not by DeckStudio. Unzip the
          download, run the setup as administrator, and restart the computer if it asks. If you hear
          nothing from the computer after that, choose your speakers again in the sound settings of
          Windows.
        </>,
        <Button variant="primary" onClick={() => act(openLink(VB_CABLE_URL))}>
          Open the VB-CABLE page
        </Button>,
      )
  }
}
