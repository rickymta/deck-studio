import {
  MAX_GAIN,
  outputOptions,
  type MicrophoneSettings as Settings,
  type MicrophoneState,
} from '../../lib/microphone'
import Field from '../ui/Field'
import Select from '../ui/Select'
import Toggle from '../ui/Toggle'

interface Props {
  state: MicrophoneState
  settings: Settings
  onChange: (next: Settings) => void
}

/** Applies to whichever phone is the microphone. */
export default function MicrophoneSettings({ state, settings, onChange }: Props) {
  return (
    <div className="space-y-4">
      <label className="flex w-fit flex-wrap items-center gap-3 text-sm">
        Volume
        <input
          type="range"
          min={0}
          max={MAX_GAIN}
          step={5}
          value={settings.gain}
          onChange={(e) => onChange({ ...settings, gain: Number(e.target.value) })}
          className="w-56 accent-accent"
        />
        <span className="w-12 text-right text-muted tabular-nums">{settings.gain}%</span>
      </label>
      <Toggle
        label="Reduce background noise"
        checked={settings.noiseSuppression}
        onChange={(noiseSuppression) => onChange({ ...settings, noiseSuppression })}
      />
      <Field label="Send the sound to">
        <Select
          value={settings.output ?? ''}
          options={outputOptions({ ...state, settings })}
          onChange={(id) => onChange({ ...settings, output: id === '' ? null : id })}
          className="max-w-full"
        />
      </Field>
      {state.driverError && <p className="text-sm text-warn">{state.driverError}</p>}
      {!state.soundStudio && state.output && !state.output.virtual && (
        <p className="text-sm text-warn">
          This does not look like a virtual cable. Other programs may not be able to record it, and
          a phone that hears itself from a speaker makes a loud howl.
        </p>
      )}
    </div>
  )
}
