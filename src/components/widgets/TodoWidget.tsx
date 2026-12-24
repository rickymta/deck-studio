import { sortTodos } from '../../lib/dashboard'
import { fmtDue } from '../../lib/format'
import type { Widget } from '../../lib/panel'
import type { PreviewData } from '../../lib/preview'
import FittingRows from './FittingRows'
import { flag } from './options'
import WidgetCard, { WidgetEmpty, WidgetLabel } from './WidgetCard'

export default function TodoWidget({ widget, data }: { widget: Widget; data: PreviewData }) {
  const showDone = flag(widget.options, 'showDone', true)
  const todos = sortTodos(data.todos).filter((todo) => showDone || !todo.done)
  // A narrow, tall list has room for the due date under the title, not next to it.
  const stacked = widget.w < 6 && widget.h >= 4
  return (
    <WidgetCard>
      <WidgetLabel color="var(--color-accent)">To-do</WidgetLabel>
      {todos.length === 0 ? (
        <WidgetEmpty>Nothing to do</WidgetEmpty>
      ) : (
        <FittingRows>
          {todos.map((todo) => (
            <li
              key={todo.id}
              className={`flex w-full shrink-0 items-center gap-[0.7em] py-[0.42em] text-[clamp(10px,6.6cqmin,16px)] ${todo.done ? 'opacity-45' : ''}`}
            >
              <span
                className={`grid size-[1.25em] shrink-0 place-items-center rounded-full border-[1.5px] ${todo.done ? 'border-accent bg-accent text-bg' : 'border-muted'}`}
              >
                {todo.done && (
                  <svg viewBox="0 0 12 12" className="size-[0.8em]" aria-hidden>
                    <path
                      d="M2.5 6.5l2.5 2.5l4.5-5.5"
                      fill="none"
                      stroke="currentColor"
                      strokeWidth={2}
                      strokeLinecap="round"
                      strokeLinejoin="round"
                    />
                  </svg>
                )}
              </span>
              <div
                className={`flex min-w-0 flex-1 ${stacked ? 'flex-col' : 'items-center gap-[0.7em]'}`}
              >
                <span
                  className={`min-w-0 truncate ${stacked ? '' : 'flex-1'} ${todo.done ? 'line-through' : ''}`}
                >
                  {todo.title}
                </span>
                {todo.due && (
                  <span className="shrink-0 text-[0.8em] tabular-nums text-muted">
                    {fmtDue(todo.due, todo.dueTime)}
                  </span>
                )}
              </div>
            </li>
          ))}
        </FittingRows>
      )}
    </WidgetCard>
  )
}
