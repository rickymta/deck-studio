import { useState } from 'react'
import type { PageConfig } from '../../lib/deck'
import { buttonOff, type OffPlugins } from '../../lib/plugins'
import FaceThumb from './FaceThumb'
import { inputClass } from '../ui/Field'

export const SLOT_MIME = 'application/x-deck-slot'
export const PRESET_MIME = 'application/x-deck-preset'

interface Props {
  page: PageConfig
  off: OffPlugins
  selectedSlot: number | null
  onSelect: (slot: number | null) => void
  onMove: (from: number, to: number, copy: boolean) => void
  onDropPreset: (slot: number, presetId: string) => void
  onDelete: (slot: number) => void
  onGrid: (rows: number, cols: number) => void
}

const SIZES = [1, 2, 3, 4, 5, 6, 7, 8]

export default function GridEditor({
  page,
  off,
  selectedSlot,
  onSelect,
  onMove,
  onDropPreset,
  onDelete,
  onGrid,
}: Props) {
  const [over, setOver] = useState<number | null>(null)
  const [trash, setTrash] = useState(false)
  const folder = page.parent !== null
  const count = page.rows * page.cols
  const bySlot = new Map(page.buttons.map((b) => [b.slot, b]))

  const accepts = (e: React.DragEvent) =>
    e.dataTransfer.types.includes(SLOT_MIME) || e.dataTransfer.types.includes(PRESET_MIME)

  const drop = (slot: number) => (e: React.DragEvent) => {
    e.preventDefault()
    setOver(null)
    const preset = e.dataTransfer.getData(PRESET_MIME)
    const from = e.dataTransfer.getData(SLOT_MIME)
    if (preset) onDropPreset(slot, preset)
    else if (from !== '') onMove(Number(from), slot, e.ctrlKey || e.altKey)
  }

  return (
    <section
      aria-label="Button grid"
      className="self-start rounded-card border border-line bg-card p-4"
    >
      <div className="mb-2 flex items-center gap-3 text-sm">
        <label>
          Rows{' '}
          <select
            aria-label="Rows"
            value={page.rows}
            onChange={(e) => onGrid(Number(e.target.value), page.cols)}
            className={inputClass}
          >
            {SIZES.map((n) => (
              <option key={n}>{n}</option>
            ))}
          </select>
        </label>
        <label>
          Columns{' '}
          <select
            aria-label="Columns"
            value={page.cols}
            onChange={(e) => onGrid(page.rows, Number(e.target.value))}
            className={inputClass}
          >
            {SIZES.map((n) => (
              <option key={n}>{n}</option>
            ))}
          </select>
        </label>
        <span className="text-xs text-muted">Drag to move · Ctrl/Alt-drag to copy</span>
      </div>
      <div
        className="grid gap-2"
        style={{ gridTemplateColumns: `repeat(${page.cols}, minmax(0, 1fr))` }}
      >
        {Array.from({ length: count }, (_, slot) => {
          const b = bySlot.get(slot)
          if (folder && slot === 0) {
            return (
              <div
                key={slot}
                aria-label="Back button (reserved)"
                className="flex aspect-square flex-col items-center justify-center rounded-lg border border-line bg-bg text-xs text-muted/60 opacity-50"
              >
                ← Back
              </div>
            )
          }
          const common = {
            onDragOver: (e: React.DragEvent) => {
              if (accepts(e)) {
                e.preventDefault()
                setOver(slot)
              }
            },
            onDragLeave: () => setOver((o) => (o === slot ? null : o)),
            onDrop: drop(slot),
          }
          const ring =
            over === slot ? 'ring-2 ring-accent' : selectedSlot === slot ? 'ring-2 ring-text' : ''
          if (!b) {
            return (
              <button
                key={slot}
                type="button"
                aria-label={`Empty slot ${slot + 1}`}
                onClick={() => onSelect(slot)}
                {...common}
                className={`aspect-square rounded-lg border border-dashed border-line text-muted/60 hover:border-muted ${ring}`}
              >
                +
              </button>
            )
          }
          const missing = buttonOff(b.action, off)
          return (
            <button
              key={slot}
              type="button"
              draggable
              aria-label={`Slot ${slot + 1}: ${b.label || b.id}${missing ? ` (${missing} is off)` : ''}`}
              aria-pressed={selectedSlot === slot}
              onClick={() => onSelect(slot)}
              onKeyDown={(e) => {
                if (e.key === 'Delete' || e.key === 'Backspace') onDelete(slot)
              }}
              onDragStart={(e) => {
                e.dataTransfer.setData(SLOT_MIME, String(slot))
                e.dataTransfer.effectAllowed = 'copyMove'
              }}
              {...common}
              style={{ backgroundColor: b.bg, color: b.fg }}
              className={`relative flex aspect-square flex-col items-center justify-center gap-1 overflow-hidden rounded-lg p-1 text-xs ${ring}`}
            >
              <FaceThumb face={b.face} size={36} />
              <span className="max-w-full truncate">{b.label}</span>
              {missing && (
                <span className="absolute inset-0 grid place-items-center bg-bg/75 p-1 text-center text-text">
                  {missing} is off
                </span>
              )}
            </button>
          )
        })}
      </div>
      <div
        onDragOver={(e) => {
          if (e.dataTransfer.types.includes(SLOT_MIME)) {
            e.preventDefault()
            setTrash(true)
          }
        }}
        onDragLeave={() => setTrash(false)}
        onDrop={(e) => {
          e.preventDefault()
          setTrash(false)
          const from = e.dataTransfer.getData(SLOT_MIME)
          if (from !== '') onDelete(Number(from))
        }}
        className={`mt-3 rounded border border-dashed px-2 py-1 text-center text-xs ${trash ? 'border-danger/50 text-danger' : 'border-line text-muted'}`}
      >
        Drop a button here to delete it
      </div>
    </section>
  )
}
