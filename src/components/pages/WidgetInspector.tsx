import { useState, type ReactNode } from 'react'
import { GRID, type Widget, type WidgetSpec } from '../../lib/panel'
import OffNote from '../OffNote'
import Button from '../ui/Button'
import Card from '../ui/Card'
import Field, { inputClass } from '../ui/Field'
import Icon from '../ui/Icon'
import OptionsForm from './options'

interface NumberProps {
  label: string
  value: number
  max: number
  onChange: (value: number) => void
}

/** Typed values apply on Enter or when the field is left, steps at once; a refused one reverts. */
function NumberField({ label, value, max, onChange }: NumberProps) {
  const [typed, setTyped] = useState<string | null>(null)
  const apply = () => {
    if (typed) onChange(Number(typed))
    setTyped(null)
  }
  return (
    <Field label={label}>
      <input
        type="number"
        min={1}
        max={max}
        value={typed ?? value}
        onChange={(e) => {
          // Only typing carries an input type; the arrows of the field do not.
          if ((e.nativeEvent as InputEvent).inputType) setTyped(e.target.value)
          else {
            setTyped(null)
            onChange(Number(e.target.value))
          }
        }}
        onBlur={apply}
        onKeyDown={(e) => {
          if (e.key === 'Enter') apply()
        }}
        className={`${inputClass} w-full`}
      />
    </Field>
  )
}

interface Props {
  widget: Widget
  spec: WidgetSpec
  /** The plugin that takes it away from phones, if one does. */
  off: string | null
  /** What it has instead of options. */
  children?: ReactNode
  /** `typing` names the field while text is typed in it. */
  onOptions: (patch: Record<string, unknown>, typing?: string) => void
  onMove: (x: number, y: number) => void
  onResize: (w: number, h: number) => void
  onDuplicate: () => void
  onRemove: () => void
  onClose: () => void
}

/** Options and place of the selected widget. Columns and rows count from 1. */
export default function WidgetInspector({
  widget,
  spec,
  off,
  children,
  onOptions,
  onMove,
  onResize,
  onDuplicate,
  onRemove,
  onClose,
}: Props) {
  const { x, y, w, h } = widget
  return (
    <Card
      title={spec.name}
      description={spec.description}
      action={
        <Button size="xs" aria-label="Close" title="Close" onClick={onClose}>
          <Icon name="close" />
        </Button>
      }
    >
      <div className="space-y-3">
        {off && <OffNote what="widget" plugin={off} />}
        {children ?? <OptionsForm widget={widget} onChange={onOptions} />}
      </div>
      <div className="mt-4 grid grid-cols-4 gap-2">
        <NumberField
          label="Column"
          value={x + 1}
          max={GRID.cols}
          onChange={(n) => onMove(n - 1, y)}
        />
        <NumberField label="Row" value={y + 1} max={GRID.rows} onChange={(n) => onMove(x, n - 1)} />
        <NumberField label="Width" value={w} max={GRID.cols} onChange={(n) => onResize(n, h)} />
        <NumberField label="Height" value={h} max={GRID.rows} onChange={(n) => onResize(w, n)} />
      </div>
      <p className="mt-2 text-xs text-muted">
        Smallest size {spec.minW} × {spec.minH}
      </p>
      <div className="mt-4 flex gap-2">
        {widget.type !== 'deck' && <Button onClick={onDuplicate}>Duplicate</Button>}
        <Button variant="danger" onClick={onRemove}>
          Remove
        </Button>
      </div>
    </Card>
  )
}
