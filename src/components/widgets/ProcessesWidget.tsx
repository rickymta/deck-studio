import type { Widget } from '../../lib/panel'
import type { PreviewData } from '../../lib/preview'
import FittingRows from './FittingRows'
import { text } from './options'
import WidgetCard, { WidgetEmpty, WidgetLabel } from './WidgetCard'

const MAX_ROWS = 10

const memory = (mb: number) => (mb < 1024 ? `${mb} MB` : `${(mb / 1024).toFixed(1)} GB`)

export default function ProcessesWidget({ widget, data }: { widget: Widget; data: PreviewData }) {
  const byMemory = text(widget.options, 'sort') === 'memory'
  const rows = (byMemory ? data.procs?.byMem : data.procs?.byCpu)?.slice(0, MAX_ROWS) ?? []
  return (
    <WidgetCard>
      <WidgetLabel color={byMemory ? 'var(--color-ram)' : 'var(--color-cpu)'}>
        {byMemory ? 'Top memory' : 'Top CPU'}
      </WidgetLabel>
      {rows.length === 0 ? (
        <WidgetEmpty>—</WidgetEmpty>
      ) : (
        <FittingRows>
          {rows.map((row, i) => (
            <li
              key={i}
              className="flex w-full shrink-0 items-baseline py-[0.32em] text-[clamp(9px,6.4cqmin,15px)] tabular-nums"
            >
              <span className="min-w-0 flex-1 truncate">{row.name}</span>
              <span className="w-[3.8em] shrink-0 text-right">{row.cpuPct.toFixed(1)}%</span>
              <span className="w-[4.6em] shrink-0 text-right text-muted">{memory(row.memMB)}</span>
            </li>
          ))}
        </FittingRows>
      )}
    </WidgetCard>
  )
}
