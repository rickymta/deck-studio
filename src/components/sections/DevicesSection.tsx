import type { DeviceView } from '../../lib/pairing'
import { endpoints, type ServerInfo } from '../../lib/serverInfo'
import Alert from '../Alert'
import DeviceList from '../DeviceList'
import NotificationSettings from '../NotificationSettings'
import PairingPanel from '../PairingPanel'
import PhoneAppCard from '../PhoneAppCard'
import Card from '../ui/Card'

interface Props {
  info: ServerInfo | null
  devices: DeviceView[]
  /** Why the device list could not be read, if it could not. */
  failure: string | null
  now: number
  onChanged: () => void
}

export default function DevicesSection({ info, devices, failure, now, onChanged }: Props) {
  const list = info ? endpoints(info) : []
  const app = <PhoneAppCard key="app" addresses={list.join()} />
  // The key keeps "Paired: …" on screen when the first phone moves this card.
  const pairing = <PairingPanel key="pairing" devices={devices} />
  return (
    <div className="space-y-4">
      <Alert message={failure} />
      {devices.length > 0 && <DeviceList devices={devices} now={now} onChanged={onChanged} />}
      {devices.length > 0 ? [pairing, app] : [app, pairing]}
      <Card title="Manual address" description="Or enter one of these addresses on your phone.">
        {list.length > 0 ? (
          <ul className="space-y-1 font-mono text-lg">
            {list.map((endpoint) => (
              <li key={endpoint}>{endpoint}</li>
            ))}
          </ul>
        ) : (
          <p className="text-sm text-muted">No network address found.</p>
        )}
      </Card>
      <NotificationSettings about="battery" />
    </div>
  )
}
