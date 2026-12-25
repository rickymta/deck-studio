import type { DeviceView } from '../../lib/pairing'
import { pluginCall, type Plugin } from '../../lib/plugins'
import type { WebcamState } from '../../lib/webcam'
import WebcamSection from './WebcamSection'

interface Props {
  /** The webcam plugin, which runs or is starting. */
  plugin: Plugin
  /** The paired phones. */
  devices: DeviceView[]
}

/** The one place where the page of the webcam plugin is mounted. */
export default function WebcamPage({ plugin, devices }: Props) {
  return (
    <WebcamSection
      state={plugin.state as WebcamState | null}
      devices={devices}
      call={(method, params) => pluginCall(plugin.id, method, params)}
    />
  )
}
