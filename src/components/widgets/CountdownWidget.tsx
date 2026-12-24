import { fmtCountdown } from '../../lib/format'
import type { Widget } from '../../lib/panel'
import type { PreviewData } from '../../lib/preview'
import BigValue from './BigValue'
import { text } from './options'
import WidgetCard, { WidgetLabel } from './WidgetCard'

export default function CountdownWidget({ widget, data }: { widget: Widget; data: PreviewData }) {
  // `YYYY-MM-DDTHH:MM` without a zone is local time.
  const target = new Date(text(widget.options, 'target'))
  const known = !Number.isNaN(target.getTime())
  return (
    <WidgetCard>
      <WidgetLabel color="var(--color-accent)">
        {text(widget.options, 'title') || 'Countdown'}
      </WidgetLabel>
      <div className="flex min-h-0 flex-1 flex-col justify-center gap-[5cqh]">
        <BigValue
          text={known ? fmtCountdown(target.getTime(), data.now) : '—'}
          className="text-[min(38cqh,19cqw)]"
        />
        {known && widget.h > 1 && (
          <div className="truncate text-[clamp(9px,7.5cqmin,14px)] text-muted">
            {target.toLocaleString('en-US', {
              month: 'short',
              day: 'numeric',
              year: 'numeric',
              hour: '2-digit',
              minute: '2-digit',
              hourCycle: 'h23',
            })}
          </div>
        )}
      </div>
    </WidgetCard>
  )
}
