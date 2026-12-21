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
    <section className="mt-8">
      <h2 className="text-sm uppercase tracking-wide text-zinc-400">Paired devices</h2>
      {failure && (
        <div
          role="alert"
          className="mt-2 rounded-lg border border-red-500 bg-red-950 p-3 text-red-200"
        >
          {failure}
        </div>
      )}
      {devices.length === 0 ? (
        <p className="mt-2 text-zinc-400">No paired devices yet.</p>
      ) : (
        <ul className="mt-2 divide-y divide-zinc-800">
          {sortDevices(devices).map((device) => (
            <li key={device.deviceId} className="flex items-center gap-3 py-2">
              <span
                role="img"
                aria-label={device.connected ? 'Connected' : 'Offline'}
                className={`h-2.5 w-2.5 rounded-full ${device.connected ? 'bg-green-500' : 'bg-zinc-600'}`}
              />
              <span className="flex-1">
                <span className="block">{device.name}</span>
                <span className="block text-sm text-zinc-400">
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
                  <span className="text-sm text-zinc-300">
                    Revoke {device.name}? This phone will need to pair again.
                  </span>
                  <button
                    type="button"
                    onClick={() => void revoke(device)}
                    className="rounded border border-red-500 px-3 py-1 text-sm text-red-200 hover:bg-red-950"
                  >
                    Confirm
                  </button>
                  <button
                    type="button"
                    onClick={() => setPending(cancelRevoke())}
                    className="rounded border border-zinc-600 px-3 py-1 text-sm hover:bg-zinc-800"
                  >
                    Cancel
                  </button>
                </span>
              ) : (
                <button
                  type="button"
                  onClick={() => setPending(requestRevoke(pending, device.deviceId))}
                  className="rounded border border-zinc-600 px-3 py-1 text-sm hover:bg-zinc-800"
                >
                  Revoke
                </button>
              )}
            </li>
          ))}
        </ul>
      )}
    </section>
  )
}
