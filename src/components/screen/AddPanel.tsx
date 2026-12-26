import type { Preset } from '../../lib/deck'
import type { WidgetSpec } from '../../lib/panel'
import PresetLibrary from '../buttons/PresetLibrary'
import WidgetCatalog from '../pages/WidgetCatalog'
import Button from '../ui/Button'
import Card from '../ui/Card'

export type AddTab = 'widgets' | 'buttons'

interface Props {
  tab: AddTab
  onTab: (tab: AddTab) => void
  /** False while a set is open that no page shows: there is no place for widgets. */
  widgets: boolean
  specs: WidgetSpec[]
  onWidget: (spec: WidgetSpec) => void
  /** Whether there is a grid to put buttons in. */
  grid: boolean
  /** The empty slot the next button goes to; null for the first one. */
  slot: number | null
  presets: Preset[]
  onGrid: () => void
  onEmpty: () => void
  onPreset: (preset: Preset) => void
}

/** What can be added to the open page. */
export default function AddPanel(props: Props) {
  const { tab, onTab, widgets, grid, slot } = props
  const open = widgets ? tab : 'buttons'
  const tabs: { id: AddTab; label: string }[] = [
    { id: 'widgets', label: 'Widgets' },
    { id: 'buttons', label: 'Buttons' },
  ]
  return (
    <Card title="Add">
      {widgets && (
        <div role="tablist" className="mb-3 flex gap-1 rounded-lg bg-bg p-1">
          {tabs.map(({ id, label }) => (
            <button
              key={id}
              type="button"
              role="tab"
              aria-selected={open === id}
              onClick={() => onTab(id)}
              className={`flex-1 rounded-md px-3 py-1 text-sm ${open === id ? 'bg-white/10 text-text' : 'text-muted hover:text-text'}`}
            >
              {label}
            </button>
          ))}
        </div>
      )}
      {open === 'widgets' ? (
        <WidgetCatalog specs={props.specs} onAdd={props.onWidget} />
      ) : grid ? (
        <>
          <p className="mb-3 text-xs text-muted">
            {slot === null
              ? 'Click a button to put it in the first empty slot, or drag it onto the phone.'
              : `The next button goes to slot ${slot + 1}.`}
          </p>
          <Button className="mb-3 w-full" onClick={props.onEmpty}>
            Empty button
          </Button>
          <PresetLibrary presets={props.presets} onPlace={props.onPreset} />
        </>
      ) : (
        <>
          <p className="mb-3 text-sm text-muted">Buttons go into a grid. This page has none yet.</p>
          <Button variant="primary" onClick={props.onGrid}>
            Add a button grid
          </Button>
        </>
      )}
    </Card>
  )
}
