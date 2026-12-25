import type { Widget } from '../../lib/panel'
import WidgetCard, { WidgetLabel } from './WidgetCard'

/** Drawn as switched off: whether it plays is up to each phone. */
export default function SpeakerWidget({ widget }: { widget: Widget }) {
  const small = widget.h < 2
  return (
    <WidgetCard bare={small}>
      {!small && <WidgetLabel color="var(--color-media)">Speaker</WidgetLabel>}
      <div className="flex min-h-0 flex-1 items-center gap-[5cqw]">
        <span
          className={`flex aspect-square shrink-0 items-center justify-center rounded-full bg-line ${
            small ? 'w-[min(80cqh,30cqw)]' : 'w-[min(56cqh,30cqw)]'
          }`}
        >
          <svg viewBox="0 0 24 24" aria-hidden className="w-[55%]">
            <path d="M3 9h4l5-4.5v15L7 15H3z" fill="var(--color-text)" />
            <path
              d="M14.83 9.17a4 4 0 0 1 0 5.66M17.3 6.7a7.5 7.5 0 0 1 0 10.6"
              fill="none"
              stroke="var(--color-text)"
              strokeWidth={2}
              strokeLinecap="round"
            />
          </svg>
        </span>
        <span className="min-w-0">
          <span className="block truncate text-[clamp(12px,min(20cqh,9cqw),30px)] font-bold">
            Off
          </span>
          <span className="block truncate text-[clamp(9px,min(12cqh,5.2cqw),17px)] text-muted">
            Tap to hear the computer
          </span>
        </span>
      </div>
    </WidgetCard>
  )
}
