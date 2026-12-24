import { describe, expect, it } from 'vitest'
import type { Rect } from './panel'
import { DRAG_THRESHOLD, dragRect, emptyCells, gridBox, isDrag } from './phoneFrame'

const rect = (x: number, y: number, w: number, h: number): Rect => ({ x, y, w, h })
// 12 columns of 72 px and 6 rows of 52 px, 8 px apart: one step is 80 × 60 px.
const AREA = { width: 952, height: 352 }

describe('gridBox', () => {
  it('spans whole steps and leaves the gap out of the size', () => {
    expect(gridBox(rect(3, 2, 6, 3))).toEqual({
      left: 'calc((100% + 8px) * 0.25)',
      top: `calc((100% + 8px) * ${2 / 6})`,
      width: 'calc((100% + 8px) * 0.5 - 8px)',
      height: 'calc((100% + 8px) * 0.5 - 8px)',
    })
  })
})

describe('isDrag', () => {
  it('needs the pointer to leave the click tolerance', () => {
    expect(isDrag(0, 0)).toBe(false)
    expect(isDrag(DRAG_THRESHOLD - 1, 0)).toBe(false)
    expect(isDrag(0, -DRAG_THRESHOLD)).toBe(true)
    expect(isDrag(3, 3)).toBe(true)
  })
})

describe('dragRect', () => {
  const start = rect(3, 2, 4, 2)

  it('moves to the nearest cell', () => {
    expect(dragRect('move', start, 39, 29, AREA)).toEqual(start)
    expect(dragRect('move', start, 41, 31, AREA)).toEqual(rect(4, 3, 4, 2))
    expect(dragRect('move', start, -160, -60, AREA)).toEqual(rect(1, 1, 4, 2))
  })

  it('reports a target outside the grid as it is, so it can be refused', () => {
    expect(dragRect('move', start, -400, 0, AREA)).toEqual(rect(-2, 2, 4, 2))
  })

  it('resizes from the bottom-right corner, never under one cell', () => {
    expect(dragRect('resize', start, 160, 60, AREA)).toEqual(rect(3, 2, 6, 3))
    expect(dragRect('resize', start, -80, 0, AREA)).toEqual(rect(3, 2, 3, 2))
    expect(dragRect('resize', start, -900, -900, AREA)).toEqual(rect(3, 2, 1, 1))
  })
})

describe('emptyCells', () => {
  it('lists the cells no widget covers', () => {
    expect(emptyCells([])).toHaveLength(72)
    expect(emptyCells([rect(0, 0, 12, 5)])).toEqual(
      Array.from({ length: 12 }, (_, x) => ({ x, y: 5 })),
    )
  })
})
