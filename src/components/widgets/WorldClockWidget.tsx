import { zoneTime } from '../../lib/format'
import type { Widget } from '../../lib/panel'
import type { PreviewData } from '../../lib/preview'
import WidgetCard, { WidgetEmpty, WidgetLabel } from './WidgetCard'

interface Zone {
  label: string
  tz: string
}

export default function WorldClockWidget({ widget, data }: { widget: Widget; data: PreviewData }) {
  const zones = Array.isArray(widget.options.zones) ? (widget.options.zones as Zone[]) : []
  if (zones.length === 0) {
    return (
      <WidgetCard>
        <WidgetLabel color="var(--color-accent)">World clocks</WidgetLabel>
        <WidgetEmpty>No time zones</WidgetEmpty>
      </WidgetCard>
    )
  }
  const timeSize = `min(34cqh, ${34 / zones.length}cqw)`
  return (
    <WidgetCard>
      <div className="flex min-h-0 flex-1 items-center divide-x divide-line">
        {zones.map((zone, i) => (
          <div key={i} className="min-w-0 flex-1 px-[1cqw] text-center">
            <div className="truncate text-[clamp(7px,7cqmin,13px)] font-semibold uppercase tracking-[0.1em] text-muted">
              {zone.label || zone.tz}
            </div>
            <div
              className="mt-[4cqh] font-light leading-none tabular-nums"
              style={{ fontSize: timeSize }}
            >
              {zoneTime(zone.tz, data.now, false) ?? '—'}
            </div>
          </div>
        ))}
      </div>
    </WidgetCard>
  )
}
