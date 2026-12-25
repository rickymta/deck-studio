import type { DeviceView } from '../../lib/pairing'
import type { Plugin } from '../../lib/plugins'

interface Props {
  /** The microphone plugin, which runs or is starting. */
  plugin: Plugin
  /** The paired phones. */
  devices: DeviceView[]
}

/**
 * The one place where the page of the microphone plugin is mounted. `MicrophoneSection` comes with
 * the plugin itself; then this returns
 *
 *   <MicrophoneSection
 *     state={plugin.state as MicrophoneState | null}
 *     devices={devices}
 *     call={(method, params) => pluginCall(plugin.id, method, params)}
 *     openLink={openLink}
 *   />
 */
export default function MicrophonePage({ plugin, devices }: Props) {
  const connected = devices.filter((d) => d.connected).length
  return (
    <p className="text-sm text-muted">
      {plugin.name} is {plugin.status}. Phones connected: {connected}.
    </p>
  )
}
