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
  return (
    <div className="space-y-4">
      <PhoneAppCard addresses={list.join()} />
      <PairingPanel devices={devices} />
      <Alert message={failure} />
      <DeviceList devices={devices} now={now} onChanged={onChanged} />
      <NotificationSettings about="battery" />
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
    </div>
  )
}
