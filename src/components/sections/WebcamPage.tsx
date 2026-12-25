import type { DeviceView } from '../../lib/pairing'
import type { Plugin } from '../../lib/plugins'

interface Props {
  /** The webcam plugin, which runs or is starting. */
  plugin: Plugin
  /** The paired phones. */
  devices: DeviceView[]
}

/**
 * The one place where the page of the webcam plugin is mounted. `WebcamSection` comes with the
 * plugin itself; then this returns
 *
 *   <WebcamSection
 *     state={plugin.state as WebcamState | null}
 *     devices={devices}
 *     call={(method, params) => pluginCall(plugin.id, method, params)}
 *   />
 */
export default function WebcamPage({ plugin, devices }: Props) {
  const connected = devices.filter((d) => d.connected).length
  return (
    <p className="text-sm text-muted">
      {plugin.name} is {plugin.status}. Phones connected: {connected}.
    </p>
  )
}
