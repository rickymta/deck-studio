import type { Widget } from '../../lib/panel'
import { isBack, setGridStyle } from '../../lib/phoneFrame'
import { buttonOff } from '../../lib/plugins'
import type { PreviewData } from '../../lib/preview'
import { gridSet } from '../../lib/screen'
import ButtonFace from './ButtonFace'
import WidgetCard, { WidgetEmpty, WidgetLabel } from './WidgetCard'

/** The button set this grid starts with. */
export default function DeckWidget({ widget, data }: { widget: Widget; data: PreviewData }) {
  if (!data.deck) {
    return (
      <WidgetCard>
        <WidgetLabel color="var(--color-accent)">Button grid</WidgetLabel>
        <WidgetEmpty>No buttons</WidgetEmpty>
      </WidgetCard>
    )
  }
  const set = gridSet(data.deck, widget)
  return (
    // No card around it: the buttons line up with the widgets of the other pages.
    <WidgetCard bare className="px-0!">
      <div className="grid min-h-0 flex-1 gap-2" style={setGridStyle(set)}>
        {Array.from({ length: set.rows * set.cols }, (_, slot) => {
          const button = set.buttons.find((b) => b.slot === slot)
          return (
            <div key={slot} className="[container-type:size]">
              <ButtonFace
                button={button}
                back={isBack(set, slot)}
                dimmed={Boolean(button && data.off && buttonOff(button.action, data.off))}
              />
            </div>
          )
        })}
      </div>
    </WidgetCard>
  )
}
