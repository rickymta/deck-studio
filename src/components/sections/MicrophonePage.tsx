import type { MicrophoneState } from '../../lib/microphone'
import type { DeviceView } from '../../lib/pairing'
import { openLink, pluginCall, type Plugin } from '../../lib/plugins'
import MicrophoneSection from './MicrophoneSection'

interface Props {
  /** The microphone plugin, which runs or is starting. */
  plugin: Plugin
  /** The paired phones. */
  devices: DeviceView[]
}

/** The one place where the page of the microphone plugin is mounted. */
export default function MicrophonePage({ plugin, devices }: Props) {
  return (
    <MicrophoneSection
      state={plugin.state as MicrophoneState | null}
      devices={devices}
      call={(method, params) => pluginCall(plugin.id, method, params)}
      openLink={openLink}
    />
  )
}
