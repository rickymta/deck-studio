import { localDate, monthDays } from '../../lib/format'
import type { Widget } from '../../lib/panel'
import type { PreviewData } from '../../lib/preview'
import { text } from './options'
import WidgetCard, { WidgetLabel } from './WidgetCard'

const WEEKDAYS = ['S', 'M', 'T', 'W', 'T', 'F', 'S']

export default function CalendarWidget({ widget, data }: { widget: Widget; data: PreviewData }) {
  const now = new Date(data.now)
  const today = localDate(data.now)
  const weekStart = text(widget.options, 'weekStart') === 'sun' ? 'sun' : 'mon'
  const days = monthDays(now.getFullYear(), now.getMonth(), weekStart)
  const due = new Set(data.todos.filter((todo) => !todo.done).map((todo) => todo.due))

  return (
    <WidgetCard>
      <WidgetLabel color="var(--color-accent)">
        {now.toLocaleDateString('en-US', { month: 'long', year: 'numeric' })}
      </WidgetLabel>
      <div className="mt-[3cqh] grid min-h-0 flex-1 grid-cols-7 grid-rows-7 text-center text-[clamp(8px,min(5.2cqw,5.2cqh),17px)] tabular-nums">
        {days.slice(0, 7).map((day) => (
          <div
            key={day.getDay()}
            className="grid place-items-center text-[0.8em] font-semibold text-muted"
          >
            {WEEKDAYS[day.getDay()]}
          </div>
        ))}
        {days.map((day) => {
          const date = localDate(day.getTime())
          const isToday = date === today
          const tone = isToday
            ? 'bg-accent font-bold text-bg'
            : day.getMonth() === now.getMonth()
              ? ''
              : 'text-muted/40'
          return (
            <div key={date} className="grid min-h-0 place-items-center">
              <div
                className={`relative grid size-[2em] place-items-center rounded-full leading-none ${tone}`}
              >
                {day.getDate()}
                {due.has(date) && (
                  <span
                    className={`absolute bottom-[0.16em] size-[0.26em] rounded-full ${isToday ? 'bg-bg' : 'bg-net'}`}
                  />
                )}
              </div>
            </div>
          )
        })}
      </div>
    </WidgetCard>
  )
}
