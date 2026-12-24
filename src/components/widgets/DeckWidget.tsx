import type { PreviewData } from '../../lib/preview'
import FaceThumb from '../buttons/FaceThumb'
import WidgetCard, { WidgetEmpty, WidgetLabel } from './WidgetCard'

/** The home page of the button deck. */
export default function DeckWidget({ data }: { data: PreviewData }) {
  const page = data.deck?.pages.find((p) => p.id === data.deck?.home)
  if (!page) {
    return (
      <WidgetCard>
        <WidgetLabel color="var(--color-accent)">Button grid</WidgetLabel>
        <WidgetEmpty>No buttons</WidgetEmpty>
      </WidgetCard>
    )
  }
  return (
    <WidgetCard className="p-[clamp(4px,2.5cqmin,12px)]!">
      <div
        className="grid min-h-0 flex-1 gap-[clamp(3px,1.8cqmin,10px)]"
        style={{
          gridTemplateColumns: `repeat(${page.cols}, minmax(0, 1fr))`,
          gridTemplateRows: `repeat(${page.rows}, minmax(0, 1fr))`,
        }}
      >
        {Array.from({ length: page.rows * page.cols }, (_, slot) => {
          const button = page.buttons.find((b) => b.slot === slot)
          return (
            <div key={slot} className="[container-type:size]">
              {button ? (
                <div
                  className="flex h-full flex-col items-center justify-center gap-[6cqh] overflow-hidden rounded-[min(14cqmin,16px)] px-[5cqw]"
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
                <div className="h-full rounded-[min(14cqmin,16px)] border border-line/70" />
              )}
            </div>
          )
        })}
      </div>
    </WidgetCard>
  )
}
