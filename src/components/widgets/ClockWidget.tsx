import type { Widget } from '../../lib/panel'
import type { PreviewData } from '../../lib/preview'
import { flag } from './options'
import WidgetCard from './WidgetCard'

const two = (n: number) => String(n).padStart(2, '0')

export default function ClockWidget({ widget, data }: { widget: Widget; data: PreviewData }) {
  const seconds = flag(widget.options, 'seconds', true)
  const date = flag(widget.options, 'date', true)
  const status = flag(widget.options, 'status', false)
  const hour12 = flag(widget.options, 'hour12', false)

  const now = new Date(data.now)
  const hours = now.getHours()
  const time = `${hour12 ? hours % 12 || 12 : two(hours)}:${two(now.getMinutes())}`
  const battery = data.phoneBattery
  // Width of the digits against the cell, and the height the other lines leave.
  const wide = seconds || hour12 ? 31 : 38
  const tall = 90 - (date ? 18 : 0) - (status ? 10 : 0)

  return (
    <WidgetCard bare className="justify-center gap-[4cqh]">
      {status && (
        <div className="flex items-center gap-[0.6em] text-[clamp(8px,6cqmin,14px)] text-muted">
          <span className="size-[0.6em] shrink-0 rounded-full bg-[#34D399]" />
          <span className="truncate">
            <span className="text-text">{data.agentName || '—'}</span>
            {/* The round trip is known only to a phone. */}
            {' · — ms'}
            {` · ${battery ? `${battery.pct}%` : '—'}`}
          </span>
        </div>
      )}
      <div
        className="flex items-start font-extralight leading-[0.9] tracking-[-0.02em] tabular-nums"
        style={{ fontSize: `min(${wide}cqw, ${tall}cqh)` }}
      >
        <span>{time}</span>
        {(seconds || hour12) && (
          <span className="ml-[0.35em] mt-[0.12em] flex flex-col gap-[0.3em] text-[0.3em] font-light leading-none tracking-normal text-muted">
            {seconds && <span>{two(now.getSeconds())}</span>}
            {hour12 && <span className="text-[0.7em]">{hours < 12 ? 'AM' : 'PM'}</span>}
          </span>
        )}
      </div>
      {date && (
        <div className="truncate text-[clamp(9px,9cqmin,19px)] text-muted">
          {now.toLocaleDateString('en-US', { weekday: 'long', month: 'long', day: 'numeric' })}
        </div>
      )}
    </WidgetCard>
  )
}
