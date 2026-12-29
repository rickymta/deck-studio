import { useState, type ReactNode } from 'react'
import { VB_CABLE_URL, type Cable } from '../../lib/microphone'
import { FEATURE_NAME, type FeatureId, type FeatureStatus } from '../../lib/phones'
import { enablePlugin, installPlugin, openLink, type Plugin } from '../../lib/plugins'
import Alert from '../Alert'
import Button from '../ui/Button'
import type { Run } from './PhoneCard'

interface Props {
  id: FeatureId
  status: FeatureStatus
  /** Null until it is known. */
  cable: Cable | null
  /** The setup of VB-CABLE runs. */
  installing: boolean
  onInstallCable: () => void
  /** The plugin behind the feature. */
  plugin: Plugin | undefined
  run: Run
}

const SPEAKERS =
  'If you hear nothing from the computer after that, choose your speakers again in the sound settings of Windows.'
const RESTART = `needs a restart of the computer: VB-CABLE has just been installed. ${SPEAKERS}`

/** One line on what keeps phones from doing this, with the button that helps. */
export default function FeatureNotice({
  id,
  status,
  cable,
  installing,
  onInstallCable,
  plugin,
  run,
}: Props) {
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
  if (id === 'microphone' && installing) {
    return line(
      'Installing VB-CABLE… Windows may ask whether to allow changes. If nothing seems to happen, look for a blinking icon in the taskbar.',
    )
  }
  switch (status.kind) {
    case 'loading':
      return null
    case 'ready':
      return id === 'microphone' && cable === 'restart' ? line(RESTART) : null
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
      return (
        <CableNotice cable={cable} line={line} act={act} busy={busy} onInstall={onInstallCable} />
      )
  }
}

/** What to do without a virtual cable: run the setup that came with the app, or get it. */
function CableNotice({
  cable,
  line,
  act,
  busy,
  onInstall,
}: {
  cable: Cable | null
  line: (text: ReactNode, buttons?: ReactNode) => ReactNode
  act: (command: Promise<unknown>) => void
  busy: boolean
  onInstall: () => void
}) {
  const page = (variant: 'primary' | undefined, label: string) => (
    <Button variant={variant} disabled={busy} onClick={() => act(openLink(VB_CABLE_URL))}>
      {label}
    </Button>
  )
  const origin = (
    <>
      needs VB-CABLE: other programs can only record a phone through a virtual cable. It is a
      separate program by VB-Audio (www.vb-cable.com). VB-CABLE is a donationware, all
      participations are welcome. Installing it means that you accept its license.
    </>
  )
  switch (cable) {
    case null:
      return null
    case 'restart':
      return line(RESTART)
    case 'installed':
      return line(
        'does not find VB-CABLE, although it is installed. Turn it on in the sound settings of Windows, or restart the computer.',
        page(undefined, 'VB-CABLE page'),
      )
    case 'bundled':
      return line(
        <>
          {origin} Its original setup came with DeckStudio. Restart the computer afterwards.{' '}
          {SPEAKERS}
        </>,
        <>
          <Button variant="primary" disabled={busy} onClick={onInstall}>
            Install VB-CABLE
          </Button>
          {page(undefined, 'VB-CABLE page')}
        </>,
      )
    case 'missing':
      return line(
        <>
          {origin} Unzip the download, run the setup as administrator, and restart the computer.{' '}
          {SPEAKERS}
        </>,
        page('primary', 'Open the VB-CABLE page'),
      )
  }
}
