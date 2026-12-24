import { invoke } from '@tauri-apps/api/core'
import { useState } from 'react'
import {
  cancelRevoke,
  confirmRevoke,
  formatLastSeen,
  requestRevoke,
  sortDevices,
  type DeviceView,
  type PendingRevoke,
} from '../lib/pairing'
import Button from './ui/Button'
import Card from './ui/Card'

interface Props {
  devices: DeviceView[]
  now: number
  onChanged: () => void
}

export default function DeviceList({ devices, now, onChanged }: Props) {
  const [failure, setFailure] = useState<string | null>(null)

  const [pending, setPending] = useState<PendingRevoke>(null)

  const revoke = async (device: DeviceView) => {
    const step = confirmRevoke(pending, device.deviceId)
    setPending(step.pending)
    if (!step.revoke) return
    try {
      await invoke<boolean>('revoke_device', { deviceId: device.deviceId })
      setFailure(null)
    } catch (e) {
      setFailure(String(e))
    }
    onChanged()
  }

  return (
    <Card title="Paired devices">
      {failure && (
        <div
          role="alert"
          className="mt-2 rounded-lg border border-danger/50 bg-danger/10 p-3 text-danger"
        >
          {failure}
        </div>
      )}
      {devices.length === 0 ? (
        <p className="text-sm text-muted">No paired devices yet.</p>
      ) : (
        <ul className="divide-y divide-line">
          {sortDevices(devices).map((device) => (
            <li key={device.deviceId} className="flex items-center gap-3 py-2">
              <span
                role="img"
                aria-label={device.connected ? 'Connected' : 'Offline'}
                className={`h-2.5 w-2.5 rounded-full ${device.connected ? 'bg-green-500' : 'bg-muted/50'}`}
              />
              <span className="flex-1">
                <span className="block">{device.name}</span>
                <span className="block text-sm text-muted">
                  {device.connected
                    ? 'Connected'
                    : `Last seen: ${formatLastSeen(device.lastSeen, now)}`}
                </span>
              </span>
              {pending === device.deviceId ? (
                <span
                  role="group"
                  aria-label={`Confirm revoke ${device.name}`}
                  className="flex items-center gap-2"
                >
                  <span className="text-sm text-text">
                    Revoke {device.name}? This phone will need to pair again.
                  </span>
                  <Button onClick={() => void revoke(device)} variant="danger">
                    Confirm
                  </Button>
                  <Button onClick={() => setPending(cancelRevoke())}>Cancel</Button>
                </span>
              ) : (
                <Button
                  variant="danger"
                  onClick={() => setPending(requestRevoke(pending, device.deviceId))}
                >
                  Revoke
                </Button>
              )}
            </li>
          ))}
        </ul>
      )}
    </Card>
  )
}
