import { useState, type DragEvent } from 'react'
import type { ButtonDef, PageConfig } from '../../lib/deck'
import { isBack, setGridStyle } from '../../lib/phoneFrame'
import { buttonOff, type OffPlugins } from '../../lib/plugins'
import ButtonFace from '../widgets/ButtonFace'

const SLOT_MIME = 'application/x-deck-slot'
/** A preset dragged from the library carries its id. */
export const PRESET_MIME = 'application/x-deck-preset'

export interface CellActions {
  onSelect: (slot: number) => void
  /** A button that leads to another set was double-clicked. */
  onOpen: (button: ButtonDef) => void
  onBack: () => void
  onMove: (from: number, to: number, copy: boolean) => void
  onDropPreset: (slot: number, presetId: string) => void
}

interface Props extends CellActions {
  set: PageConfig
  off: OffPlugins
  selected: number | null
}

/**
 * The buttons of a set on the phone, where they are selected and dragged. Between them the
 * pointer reaches what is below: the grid itself.
 */
export default function ButtonCells({ set, off, selected, ...on }: Props) {
  const [over, setOver] = useState<number | null>(null)

  const accepts = ({ dataTransfer: { types } }: DragEvent) =>
    types.includes(SLOT_MIME) || types.includes(PRESET_MIME)
  const drop = (e: DragEvent, slot: number) => {
    e.preventDefault()
    setOver(null)
    const preset = e.dataTransfer.getData(PRESET_MIME)
    const from = e.dataTransfer.getData(SLOT_MIME)
    if (preset) on.onDropPreset(slot, preset)
    else if (from !== '') on.onMove(Number(from), slot, e.ctrlKey || e.altKey)
  }

  return (
    <div
      className="pointer-events-none relative grid h-full w-full gap-2"
      style={setGridStyle(set)}
    >
      {Array.from({ length: set.rows * set.cols }, (_, slot) => {
        const button = set.buttons.find((b) => b.slot === slot)
        const back = isBack(set, slot)
        const missing = button && buttonOff(button.action, off)
        const leads = button?.action.type === 'page' && button.action.op !== 'back'
        const name = back
          ? 'Back'
          : button
            ? `Slot ${slot + 1}: ${button.label || button.id}${missing ? ` (${missing} is off)` : ''}`
            : `Empty slot ${slot + 1}`
        const ring =
          over === slot
            ? 'ring-2 ring-accent'
            : selected === slot
              ? 'ring-2 ring-text'
              : 'hover:ring-1 hover:ring-muted/60'
        return (
          <button
            key={slot}
            type="button"
            data-slot={slot}
            aria-label={name}
            aria-pressed={back ? undefined : selected === slot}
            title={leads ? 'Double-click to open' : undefined}
            draggable={button !== undefined && !back}
            onPointerDown={(e) => e.stopPropagation()}
            onClick={() => (back ? on.onBack() : on.onSelect(slot))}
            onDoubleClick={() => button && leads && on.onOpen(button)}
            onDragStart={(e) => {
              e.dataTransfer.setData(SLOT_MIME, String(slot))
              e.dataTransfer.effectAllowed = 'copyMove'
            }}
            onDragOver={(e) => {
              if (back || !accepts(e)) return
              e.preventDefault()
              setOver(slot)
            }}
            onDragLeave={() => setOver((now) => (now === slot ? null : now))}
            onDrop={(e) => !back && drop(e, slot)}
            className={`pointer-events-auto relative min-h-0 min-w-0 cursor-pointer rounded-[16px] [container-type:size] ${ring}`}
          >
            <ButtonFace button={button} back={back} dimmed={Boolean(missing)} />
            {!button && !back && (
              <span className="absolute inset-0 grid place-items-center text-[clamp(8px,24cqmin,24px)] text-muted/50">
                +
              </span>
            )}
            {missing && (
              <span className="absolute inset-0 grid place-items-center p-1 text-center text-[clamp(6px,13cqmin,13px)] text-text">
                {missing} is off
              </span>
            )}
          </button>
        )
      })}
    </div>
  )
}
