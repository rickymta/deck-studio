import type { Widget } from '../../lib/panel'
import { batteryLow, type PhoneBattery, type PreviewData } from '../../lib/preview'
import WidgetCard, { WidgetLabel } from './WidgetCard'

export function BatteryIcon({
  battery,
  className,
}: {
  battery: PhoneBattery | null
  className: string
}) {
  const color = battery && batteryLow(battery) ? 'var(--color-danger)' : 'var(--color-accent)'
  return (
    <svg viewBox="0 0 46 24" aria-hidden className={className}>
      <rect
        x={1}
        y={1}
        width={39}
        height={22}
        rx={6}
        fill="none"
        stroke="var(--color-muted)"
        strokeWidth={1.6}
      />
      <path d="M43 9v6" stroke="var(--color-muted)" strokeWidth={3} strokeLinecap="round" />
      {battery && <rect x={4} y={4} width={0.33 * battery.pct} height={16} rx={3} fill={color} />}
      {battery?.charging && (
        <path
          d="M22 3.5L13.5 13h5.5l-1.5 7.5L26 11h-5.5z"
          fill="var(--color-text)"
          stroke="var(--color-bg)"
          strokeWidth={1.4}
          strokeLinejoin="round"
        />
      )}
    </svg>
  )
}

export default function BatteryWidget({ widget, data }: { widget: Widget; data: PreviewData }) {
  const battery = data.phoneBattery
  const small = widget.h < 2
  return (
    <WidgetCard bare={small}>
      {!small && <WidgetLabel color="var(--color-accent)">Phone battery</WidgetLabel>}
      <div className="flex min-h-0 flex-1 items-center gap-[5cqw]">
        <BatteryIcon battery={battery} className="w-[min(30cqw,76cqh)] shrink-0" />
        <span className="text-[min(50cqh,22cqw)] font-light leading-none tabular-nums">
          {battery ? battery.pct : '—'}
          {battery && <span className="ml-[0.1em] text-[0.5em] text-muted">%</span>}
        </span>
      </div>
    </WidgetCard>
  )
}
