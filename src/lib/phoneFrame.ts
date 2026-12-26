// Geometry of the phone frame in the page preview: where the grid sits in it, and which
// rect a drag points at.

import type { PageConfig } from './deck'
import { GRID, type Rect } from './panel'

/** Pixels between two neighbouring widgets. */
const GAP = 8

/** Pixels the pointer may wander and still be a click. */
export const DRAG_THRESHOLD = 4

/** CSS box of a grid rect inside the drawing area: columns and rows with a gap between them. */
export function gridBox(rect: Rect) {
  const at = (cells: number, of: number) => `calc((100% + ${GAP}px) * ${cells / of})`
  const size = (cells: number, of: number) => `calc((100% + ${GAP}px) * ${cells / of} - ${GAP}px)`
  return {
    left: at(rect.x, GRID.cols),
    top: at(rect.y, GRID.rows),
    width: size(rect.w, GRID.cols),
    height: size(rect.h, GRID.rows),
  }
}

export const isDrag = (dx: number, dy: number) => Math.hypot(dx, dy) >= DRAG_THRESHOLD

/**
 * The rect a widget at `start` is dragged to by a pointer offset in pixels, snapped to the
 * nearest cell of a drawing area of the given size. It may be invalid: the caller checks.
 */
export function dragRect(
  mode: 'move' | 'resize',
  start: Rect,
  dx: number,
  dy: number,
  area: { width: number; height: number },
): Rect {
  const { x, y, w, h } = start
  const cols = Math.round((dx * GRID.cols) / (area.width + GAP))
  const rows = Math.round((dy * GRID.rows) / (area.height + GAP))
  return mode === 'move'
    ? { x: x + cols, y: y + rows, w, h }
    : { x, y, w: Math.max(1, w + cols), h: Math.max(1, h + rows) }
}

/** Grid cells that none of `rects` covers, row by row. */
export function emptyCells(rects: Rect[]): { x: number; y: number }[] {
  const cells = Array.from({ length: GRID.cols * GRID.rows }, (_, i) => ({
    x: i % GRID.cols,
    y: Math.floor(i / GRID.cols),
  }))
  return cells.filter(
    (c) => !rects.some((r) => c.x >= r.x && c.x < r.x + r.w && c.y >= r.y && c.y < r.y + r.h),
  )
}

/** CSS grid of a button set, whose children are its slots in order. */
export const setGridStyle = ({ rows, cols }: PageConfig) => ({
  gridTemplateColumns: `repeat(${cols}, minmax(0, 1fr))`,
  gridTemplateRows: `repeat(${rows}, minmax(0, 1fr))`,
})

/** The first slot of a folder leads back; the phone puts that button there. */
export const isBack = (set: PageConfig, slot: number) => set.parent !== null && slot === 0
