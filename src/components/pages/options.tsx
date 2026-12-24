import {
  MAX_NAME,
  MAX_NOTE,
  MAX_ZONES,
  MAX_ZONE_LABEL,
  cityOf,
  zoneWithTz,
  type Zone,
} from '../../lib/pagesEdit'
import { deckPageChoices, type DeckConfig } from '../../lib/deck'
import type { Widget } from '../../lib/panel'
import PlacePicker from '../PlacePicker'
import Button from '../ui/Button'
import Field, { inputClass } from '../ui/Field'
import Icon from '../ui/Icon'
import Select, { type SelectOption } from '../ui/Select'
import Toggle from '../ui/Toggle'
import { flag, text } from '../widgets/options'

interface FormProps {
  options: Record<string, unknown>
  onChange: (patch: Record<string, unknown>) => void
}

function Flag({
  name,
  label,
  fallback,
  options,
  onChange,
}: FormProps & { name: string; label: string; fallback: boolean }) {
  return (
    <Toggle
      label={label}
      checked={flag(options, name, fallback)}
      onChange={(on) => onChange({ [name]: on })}
    />
  )
}

/** The first choice is the default. */
function Choice({
  name,
  label,
  choices,
  options,
  onChange,
}: FormProps & { name: string; label: string; choices: SelectOption[] }) {
  return (
    <Field label={label}>
      <Select
        className="w-full"
        value={text(options, name) || choices[0].value}
        options={choices}
        onChange={(value) => onChange({ [name]: value })}
      />
    </Field>
  )
}

function Title({ options, onChange }: FormProps) {
  return (
    <Field label="Title">
      <input
        value={text(options, 'title')}
        maxLength={MAX_NAME}
        onChange={(e) => onChange({ title: e.target.value })}
        className={`${inputClass} w-full`}
      />
    </Field>
  )
}

const localZone = () => Intl.DateTimeFormat().resolvedOptions().timeZone
const zoneName = (tz: string): SelectOption => ({ value: tz, label: tz.replaceAll('_', ' ') })
const ZONES = [...new Set(['UTC', ...Intl.supportedValuesOf('timeZone')])].map(zoneName)

function Zones({ options, onChange }: FormProps) {
  const zones = Array.isArray(options.zones) ? (options.zones as Zone[]) : []
  const set = (index: number, zone: Zone) =>
    onChange({ zones: zones.map((z, i) => (i === index ? zone : z)) })
  const add = () => {
    const tz = localZone()
    onChange({ zones: [...zones, { label: cityOf(tz), tz }] })
  }
  return (
    <div className="space-y-2">
      <span className="block text-xs uppercase tracking-wide text-muted">Time zones</span>
      {zones.map((zone, i) => (
        <div key={i} className="flex gap-1.5">
          <input
            aria-label={`Label of zone ${i + 1}`}
            value={zone.label}
            maxLength={MAX_ZONE_LABEL}
            onChange={(e) => set(i, { ...zone, label: e.target.value })}
            // A zone needs a label: an emptied one gets the name of its city.
            onBlur={() => {
              if (!zone.label.trim()) set(i, { ...zone, label: cityOf(zone.tz) })
            }}
            className={`${inputClass} w-24 min-w-0`}
          />
          <Select
            aria-label={`Time zone ${i + 1}`}
            className="min-w-0 flex-1"
            value={zone.tz}
            options={ZONES.some((z) => z.value === zone.tz) ? ZONES : [zoneName(zone.tz), ...ZONES]}
            onChange={(tz) => set(i, zoneWithTz(zone, tz))}
          />
          <Button
            size="xs"
            aria-label={`Remove zone ${i + 1}`}
            onClick={() => onChange({ zones: zones.filter((_, at) => at !== i) })}
          >
            <Icon name="close" />
          </Button>
        </div>
      ))}
      {zones.length < MAX_ZONES && <Button onClick={add}>Add time zone</Button>}
    </div>
  )
}

const METRICS: SelectOption[] = [
  { value: 'cpu', label: 'CPU load' },
  { value: 'gpu', label: 'GPU load' },
  { value: 'ram', label: 'Memory' },
  { value: 'net', label: 'Network' },
  { value: 'cpuTemp', label: 'CPU temperature' },
  { value: 'gpuTemp', label: 'GPU temperature' },
]
const CHARTS: SelectOption[] = [
  { value: 'cpu', label: 'CPU' },
  { value: 'gpu', label: 'GPU' },
  { value: 'net', label: 'Network' },
]
const SORTS: SelectOption[] = [
  { value: 'cpu', label: 'CPU' },
  { value: 'memory', label: 'Memory' },
]
const WEEK_STARTS: SelectOption[] = [
  { value: 'mon', label: 'Monday' },
  { value: 'sun', label: 'Sunday' },
]

/** The options of a widget's type; the defaults are those of the agent. */
export default function OptionsForm({
  widget,
  deck,
  onChange,
}: {
  widget: Widget
  /** The saved buttons; null until they are loaded. */
  deck: DeckConfig | null
  onChange: (patch: Record<string, unknown>) => void
}) {
  const form = { options: widget.options, onChange }
  switch (widget.type) {
    case 'clock':
      return (
        <>
          <Flag {...form} name="seconds" label="Seconds" fallback={true} />
          <Flag {...form} name="date" label="Date" fallback={true} />
          <Flag {...form} name="status" label="Status line" fallback={false} />
          <Flag {...form} name="hour12" label="12-hour clock" fallback={false} />
        </>
      )
    case 'worldClock':
      return <Zones {...form} />
    case 'countdown':
      return (
        <>
          <Title {...form} />
          <Field label="Target">
            <input
              type="datetime-local"
              max="9999-12-31T23:59"
              value={text(widget.options, 'target')}
              onChange={(e) => onChange({ target: e.target.value })}
              className={`${inputClass} w-full`}
            />
          </Field>
        </>
      )
    case 'calendar':
      return <Choice {...form} name="weekStart" label="Week starts on" choices={WEEK_STARTS} />
    case 'weather':
      return (
        <>
          <div>
            <h3 className="mb-1 text-xs uppercase tracking-wide text-muted">City</h3>
            <PlacePicker />
            <p className="mt-2 text-xs text-muted">
              Used by every weather widget. Saved right away.
            </p>
          </div>
          <Flag {...form} name="forecast" label="Forecast" fallback={true} />
        </>
      )
    case 'todo':
      return <Flag {...form} name="showDone" label="Show finished to-dos" fallback={true} />
    case 'note':
      return (
        <>
          <Title {...form} />
          <Field label="Text">
            <textarea
              rows={5}
              value={text(widget.options, 'text')}
              maxLength={MAX_NOTE}
              onChange={(e) => onChange({ text: e.target.value })}
              className={`${inputClass} w-full`}
            />
          </Field>
        </>
      )
    case 'deck': {
      const page = text(widget.options, 'page')
      return (
        <>
          <Field label="Buttons">
            <Select
              className="w-full"
              value={page}
              options={deckPageChoices(deck, page)}
              onChange={(value) => onChange({ page: value })}
            />
          </Field>
          <p className="text-xs text-muted">
            Which button page this grid shows. Double-click a button on the phone to edit it.
          </p>
        </>
      )
    }
    case 'metric':
      return (
        <>
          <Choice {...form} name="source" label="Source" choices={METRICS} />
          <Flag {...form} name="chart" label="Chart" fallback={true} />
        </>
      )
    case 'chart':
      return <Choice {...form} name="source" label="Source" choices={CHARTS} />
    case 'processes':
      return <Choice {...form} name="sort" label="Sort by" choices={SORTS} />
    default:
      return null
  }
}
