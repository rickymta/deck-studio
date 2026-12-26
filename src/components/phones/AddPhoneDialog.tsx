import type { DeviceView } from '../../lib/pairing'
import Button from '../ui/Button'
import Dialog from '../ui/Dialog'
import PairingPanel from './PairingPanel'
import PhoneApp from './PhoneApp'

export type AddStep = 'app' | 'pair'

interface Props {
  /** The step to show; null while the dialog is closed. */
  step: AddStep | null
  onStep: (step: AddStep | null) => void
  devices: DeviceView[]
  /** Addresses to type on the phone, with the port. */
  addresses: string[]
}

/** Gets the app onto a phone, then pairs it. Leaving the pairing step cancels the pairing. */
export default function AddPhoneDialog({ step, onStep, devices, addresses }: Props) {
  const close = () => onStep(null)
  const app = step === 'app'
  return (
    <Dialog
      open={step !== null}
      title={app ? 'Get the phone app' : 'Pair a phone'}
      onClose={close}
      footer={
        <>
          <Button className="mr-auto" onClick={() => onStep(app ? 'pair' : 'app')}>
            {app ? 'I have the app' : 'Get the phone app'}
          </Button>
          <Button onClick={close}>Close</Button>
        </>
      }
    >
      {app ? (
        <PhoneApp addresses={addresses.join()} />
      ) : (
        <PairingPanel devices={devices} addresses={addresses} />
      )}
    </Dialog>
  )
}
