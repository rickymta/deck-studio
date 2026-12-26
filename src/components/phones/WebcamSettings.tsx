import { useEffect, useState } from 'react'
import {
  frameRateOptions,
  resolutionOptions,
  resolutionValue,
  withResolution,
  type WebcamSettings as Settings,
} from '../../lib/webcam'
import { previewAuto, setPreviewAuto } from '../../lib/webcamPreview'
import Field from '../ui/Field'
import Select from '../ui/Select'
import Toggle from '../ui/Toggle'
import type { Run } from './PhoneCard'

const FACING = [
  { value: 'back', label: 'Back camera' },
  { value: 'front', label: 'Front camera' },
]

interface Props {
  settings: Settings
  onChange: (next: Settings) => void
  run: Run
}

/** Applies to whichever phone is the webcam. */
export default function WebcamSettings({ settings, onChange, run }: Props) {
  /** Whether the preview opens by itself; null until it is known. */
  const [auto, setAuto] = useState<boolean | null>(null)
  useEffect(() => {
    previewAuto()
      .then(setAuto)
      .catch((e: unknown) => console.error('cannot read the preview setting', e))
  }, [])

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap gap-4">
        <Field label="Camera">
          <Select
            value={settings.facing}
            options={FACING}
            onChange={(facing) =>
              onChange({ ...settings, facing: facing === 'front' ? 'front' : 'back' })
            }
          />
        </Field>
        <Field label="Resolution">
          <Select
            value={resolutionValue(settings)}
            options={resolutionOptions(settings)}
            onChange={(value) => onChange(withResolution(settings, value))}
          />
        </Field>
        <Field label="Frame rate">
          <Select
            value={String(settings.fps)}
            options={frameRateOptions(settings)}
            onChange={(fps) => onChange({ ...settings, fps: Number(fps) })}
          />
        </Field>
      </div>
      <p className="text-sm text-muted">
        A phone that cannot do this sends the nearest it can. Larger pictures need a better Wi-Fi
        connection.
      </p>
      <Toggle
        label="Mirror the picture"
        checked={settings.mirror}
        onChange={(mirror) => onChange({ ...settings, mirror })}
      />
      <Toggle
        label="Open the preview when the camera starts"
        checked={auto ?? true}
        disabled={auto === null}
        onChange={(on) => {
          setAuto(on)
          void run(setPreviewAuto(on)).then((ok) => {
            if (!ok) setAuto(!on)
          })
        }}
      />
    </div>
  )
}
