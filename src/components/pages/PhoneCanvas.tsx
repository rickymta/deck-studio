import { useEffect, useRef, useState, type PointerEvent } from 'react'
import type { PageConfig } from '../../lib/deck'
import { keyEdit } from '../../lib/pagesEdit'
import { placementError, type PanelPage, type Rect, type WidgetSpec } from '../../lib/panel'
import { dragRect, emptyCells, gridBox, isDrag } from '../../lib/phoneFrame'
import { widgetOff, type OffPlugins } from '../../lib/plugins'
import type { PreviewData } from '../../lib/preview'
import ButtonCells, { type CellActions } from '../screen/ButtonCells'
import { WidgetPreview } from '../widgets'
import PhoneFrame from '../widgets/PhoneFrame'

interface Props {
  page: PanelPage
  specs: WidgetSpec[]
  data: PreviewData
  off: OffPlugins
  position: { index: number; count: number }
  /** False while the section is hidden: the keyboard then belongs to another one. */
  active: boolean
  /** The buttons the grid shows now; it may be a folder of its own set. */
  set: PageConfig | null
  /** The selected slot of `set`. */
  slot: number | null
  cells: CellActions
  onRemoveButton: (slot: number) => void
  /** Only the buttons can be edited: no page has this grid. */
  locked?: boolean
  selected: string | null
  onSelect: (id: string | null) => void
  onMove: (id: string, x: number, y: number) => void
  onResize: (id: string, w: number, h: number) => void
  onRemove: (id: string) => void
}

type DragMode = 'move' | 'resize'

interface Drag {
  id: string
  mode: DragMode
  /** Pointer position and widget rect at the press. */
  fromX: number
  fromY: number
  start: Rect
  /** Where the widget would go; null until the press becomes a drag. */
  target: Rect | null
}

const sameRect = (a: Rect | null, b: Rect) =>
  a !== null && a.x === b.x && a.y === b.y && a.w === b.w && a.h === b.h

/** The open page on a phone, where its widgets are selected, moved and resized. */
export default function PhoneCanvas({
  page,
  specs,
  data,
  off,
  position,
  active,
  set,
  slot,
  cells,
  onRemoveButton,
  locked = false,
  selected,
  onSelect,
  onMove,
  onResize,
  onRemove,
}: Props) {
  const area = useRef<HTMLDivElement>(null)
  const [drag, setDrag] = useState<Drag | null>(null)
  const specOf = (id: string) => {
    const type = page.widgets.find((w) => w.id === id)?.type
    return specs.find((s) => s.type === type)
  }

  useEffect(() => {
    const widget = page.widgets.find((w) => w.id === selected)
    const button = set?.buttons.find((b) => b.slot === slot)
    if (!active || (!widget && !button)) return
    const onKey = (e: KeyboardEvent) => {
      if (e.defaultPrevented || e.ctrlKey || e.altKey || e.metaKey) return
      const typing =
        e.target instanceof Element &&
        e.target.closest('input, select, textarea, [role="dialog"]') !== null
      if (typing || document.querySelector('dialog[open]')) return
      const edit = keyEdit(e.key, e.shiftKey)
      if (!edit) return
      if (button && set) {
        if (edit.kind === 'remove') onRemoveButton(button.slot)
        else if (edit.kind === 'move') {
          const col = (button.slot % set.cols) + edit.dx
          const row = Math.floor(button.slot / set.cols) + edit.dy
          if (col < 0 || col >= set.cols || row < 0 || row >= set.rows) return
          cells.onMove(button.slot, row * set.cols + col, false)
        } else return
        e.preventDefault()
        return
      }
      if (!widget) return
      e.preventDefault()
      if (edit.kind === 'remove') onRemove(widget.id)
      else if (edit.kind === 'move') onMove(widget.id, widget.x + edit.dx, widget.y + edit.dy)
      else onResize(widget.id, widget.w + edit.dx, widget.h + edit.dy)
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [active, page, selected, set, slot, cells, onMove, onResize, onRemove, onRemoveButton])

  const press = (e: PointerEvent, id: string, mode: DragMode) => {
    if (locked || e.button !== 0 || !e.isPrimary) return
    const widget = page.widgets.find((w) => w.id === id)
    if (!widget) return
    e.stopPropagation()
    area.current?.setPointerCapture(e.pointerId)
    onSelect(id)
    const { x, y, w, h } = widget
    setDrag({
      id,
      mode,
      fromX: e.clientX,
      fromY: e.clientY,
      start: { x, y, w, h },
      target: null,
    })
  }

  const follow = (e: PointerEvent<HTMLDivElement>) => {
    if (!drag) return
    const dx = e.clientX - drag.fromX
    const dy = e.clientY - drag.fromY
    if (!drag.target && !isDrag(dx, dy)) return
    const size = e.currentTarget.getBoundingClientRect()
    const target = dragRect(drag.mode, drag.start, dx, dy, size)
    if (!sameRect(drag.target, target)) setDrag({ ...drag, target })
  }

  const release = () => {
    setDrag(null)
    if (!drag?.target) return
    // The edits refuse an invalid place, which leaves the widget where it was.
    const { x, y, w, h } = drag.target
    if (drag.mode === 'move') onMove(drag.id, x, y)
    else onResize(drag.id, w, h)
  }

  const dragged = drag && specOf(drag.id)
  const refused =
    drag?.target && dragged ? placementError(page, drag.id, drag.target, dragged) !== null : false

  return (
    <div className="max-w-[982px] rounded-[34px] border border-line bg-[#0c0e13] p-2.5 shadow-2xl shadow-black/40">
      <PhoneFrame
        ref={area}
        position={position}
        role="group"
        aria-label={`Widgets of ${page.name}`}
        className={`touch-none ${drag?.target ? 'cursor-grabbing' : ''}`}
        onPointerDownCapture={() => {
          // Selecting may unmount the field being typed in: let it apply its value first.
          if (document.activeElement instanceof HTMLElement) document.activeElement.blur()
        }}
        onPointerDown={(e) => {
          if (e.button === 0) onSelect(null)
        }}
        onPointerMove={follow}
        onPointerUp={release}
        onPointerCancel={() => setDrag(null)}
      >
        {emptyCells(page.widgets).map(({ x, y }) => (
          <div
            key={`${x}-${y}`}
            aria-hidden
            className="pointer-events-none absolute grid place-items-center"
            style={gridBox({ x, y, w: 1, h: 1 })}
          >
            <span className="h-[3px] w-[3px] rounded-full bg-muted/35" />
          </div>
        ))}
        {page.widgets.map((widget) => {
          const name = specOf(widget.id)?.name ?? widget.type
          const isSelected = widget.id === selected
          const missing = widgetOff(specOf(widget.id), off)
          const isGrid = widget.type === 'deck' && set !== null
          return (
            <div
              key={widget.id}
              className={`group absolute ${drag?.target && drag.id === widget.id ? 'opacity-40' : ''}`}
              style={gridBox(widget)}
            >
              {!isGrid && (
                <div
                  aria-hidden
                  inert
                  className={`pointer-events-none h-full w-full ${missing ? 'opacity-25' : ''}`}
                >
                  <WidgetPreview widget={widget} data={data} />
                </div>
              )}
              {missing && (
                <span
                  aria-hidden
                  className="pointer-events-none absolute inset-0 grid place-items-center p-1 text-center text-xs text-text"
                >
                  <span className="max-w-full rounded-md bg-bg/80 px-2 py-0.5">
                    {missing} is off
                  </span>
                </span>
              )}
              {!locked && (
                <button
                  type="button"
                  aria-label={missing ? `${name} (${missing} is off)` : name}
                  aria-pressed={isSelected}
                  onPointerDown={(e) => press(e, widget.id, 'move')}
                  // A pointer selects on press; this is Enter and Space.
                  onClick={() => onSelect(widget.id)}
                  className={`absolute inset-0 cursor-grab touch-none rounded-[16px] ${isSelected ? 'ring-2 ring-accent' : 'hover:ring-1 hover:ring-muted/50'}`}
                />
              )}
              {isGrid && <ButtonCells set={set} off={off} selected={slot} {...cells} />}
              {isGrid && !locked && (
                <div
                  aria-hidden
                  data-handle
                  title="Click to select the grid, drag to move it"
                  onPointerDown={(e) => press(e, widget.id, 'move')}
                  className={`absolute -top-1.5 -left-1.5 grid size-6 cursor-grab touch-none place-items-center rounded-lg border bg-card text-xs ${isSelected ? 'border-accent text-accent' : 'border-line text-muted opacity-0 group-hover:opacity-100'}`}
                >
                  ⠿
                </div>
              )}
              {!locked && (
                <div
                  aria-hidden
                  data-resize={widget.id}
                  onPointerDown={(e) => press(e, widget.id, 'resize')}
                  className={`absolute bottom-0 right-0 h-5 w-5 cursor-nwse-resize touch-none ${isSelected ? '' : 'opacity-0 group-hover:opacity-100'}`}
                >
                  <span
                    className={`absolute bottom-1 right-1 h-2.5 w-2.5 rounded-br-[6px] border-b-2 border-r-2 ${isSelected ? 'border-accent' : 'border-muted'}`}
                  />
                </div>
              )}
            </div>
          )
        })}
        {drag?.target && (
          <div
            data-ghost={refused ? 'refused' : 'ok'}
            className={`pointer-events-none absolute rounded-[16px] border-2 border-dashed ${refused ? 'border-danger bg-danger/15' : 'border-accent bg-accent/15'}`}
            style={gridBox(drag.target)}
          />
        )}
      </PhoneFrame>
    </div>
  )
}
