import { deckPageOf } from '../../lib/deck'
import type { Widget } from '../../lib/panel'
import { buttonOff } from '../../lib/plugins'
import type { PreviewData } from '../../lib/preview'
import FaceThumb from '../buttons/FaceThumb'
import { text } from './options'
import WidgetCard, { WidgetEmpty, WidgetLabel } from './WidgetCard'

/** The page of the button deck this grid starts on. */
export default function DeckWidget({ widget, data }: { widget: Widget; data: PreviewData }) {
  const page = data.deck && deckPageOf(data.deck, text(widget.options, 'page'))
  if (!page) {
    return (
      <WidgetCard>
        <WidgetLabel color="var(--color-accent)">Button grid</WidgetLabel>
        <WidgetEmpty>No buttons</WidgetEmpty>
      </WidgetCard>
    )
  }
  return (
    // No card around it: the buttons line up with the widgets of the other pages.
    <WidgetCard bare className="px-0!">
      <div
        className="grid min-h-0 flex-1 gap-2"
        style={{
          gridTemplateColumns: `repeat(${page.cols}, minmax(0, 1fr))`,
          gridTemplateRows: `repeat(${page.rows}, minmax(0, 1fr))`,
        }}
      >
        {Array.from({ length: page.rows * page.cols }, (_, slot) => {
          const button = page.buttons.find((b) => b.slot === slot)
          return (
            <div key={slot} data-slot={slot} className="[container-type:size]">
              {button ? (
                <div
                  className={`flex h-full flex-col items-center justify-center gap-[6cqh] overflow-hidden rounded-[min(22cqmin,20px)] px-[5cqw] ${data.off && buttonOff(button.action, data.off) ? 'opacity-25' : ''}`}
                  style={{ backgroundColor: button.bg, color: button.fg }}
                >
                  {/* FaceThumb has a pixel size; here the picture follows the button instead. */}
                  {button.face.kind !== 'none' && (
                    <span className="grid size-[40cqmin] place-items-center *:size-full! *:text-center *:text-[34cqmin]!">
                      <FaceThumb face={button.face} />
                    </span>
                  )}
                  {button.label && (
                    <span className="max-w-full truncate text-[clamp(5px,13cqmin,16px)] leading-tight">
                      {button.label}
                    </span>
                  )}
                </div>
              ) : (
                <div className="h-full rounded-[min(22cqmin,20px)] border border-line/70" />
              )}
            </div>
          )
        })}
      </div>
    </WidgetCard>
  )
}
