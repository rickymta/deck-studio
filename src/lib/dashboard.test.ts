import { describe, expect, it } from 'vitest'
import {
  canMove,
  canToggle,
  moveSlide,
  placeLabel,
  slideName,
  sortTodos,
  validateTodo,
  weatherLabel,
  type SlideSetting,
} from './dashboard'

const slides = (...flags: boolean[]): SlideSetting[] => {
  const ids = ['overview', 'details', 'deck', 'agenda'] as const
  return flags.map((enabled, i) => ({ id: ids[i], enabled }))
}

describe('sortTodos', () => {
  it('puts open items first, then by order', () => {
    const out = sortTodos([
      { id: 'a', done: true, order: 0 },
      { id: 'b', done: false, order: 2 },
      { id: 'c', done: false, order: 1 },
      { id: 'd', done: true, order: 3 },
    ])
    expect(out.map((t) => t.id)).toEqual(['c', 'b', 'a', 'd'])
  })

  it('does not mutate the input', () => {
    const input = [
      { done: true, order: 0 },
      { done: false, order: 1 },
    ]
    sortTodos(input)
    expect(input[0].done).toBe(true)
  })
})

describe('moveSlide', () => {
  it('moves down and up', () => {
    const s = slides(true, true, true, true)
    expect(moveSlide(s, 0, 1).map((x) => x.id)).toEqual(['details', 'overview', 'deck', 'agenda'])
    expect(moveSlide(s, 3, -1).map((x) => x.id)).toEqual(['overview', 'details', 'agenda', 'deck'])
  })

  it('is a no-op at the edges', () => {
    const s = slides(true, true, true, true)
    expect(moveSlide(s, 0, -1)).toEqual(s)
    expect(moveSlide(s, 3, 1)).toEqual(s)
    expect(moveSlide(s, 9, 1)).toEqual(s)
  })

  it('does not mutate the input', () => {
    const s = slides(true, true, true, true)
    moveSlide(s, 0, 1)
    expect(s[0].id).toBe('overview')
  })
})

describe('canToggle', () => {
  it('refuses to turn off the last enabled slide', () => {
    expect(canToggle(slides(false, false, true, false), 2)).toBe(false)
  })

  it('allows turning off when another is enabled', () => {
    expect(canToggle(slides(true, false, true, false), 2)).toBe(true)
  })

  it('always allows turning a disabled slide on', () => {
    expect(canToggle(slides(false, false, true, false), 0)).toBe(true)
  })

  it('rejects an out-of-range index', () => {
    expect(canToggle(slides(true), 5)).toBe(false)
  })
})

describe('validateTodo', () => {
  it('accepts a valid todo', () => {
    expect(validateTodo('Buy milk', '', '')).toBeNull()
    expect(validateTodo('Buy milk', 'x', '2026-12-31')).toBeNull()
  })

  it('rejects an empty or blank title', () => {
    expect(validateTodo('', '', '')).toMatch(/title/i)
    expect(validateTodo('   ', '', '')).toMatch(/title/i)
  })

  it('allows a 200 character title and rejects 201', () => {
    expect(validateTodo('a'.repeat(200), '', '')).toBeNull()
    expect(validateTodo('a'.repeat(201), '', '')).toMatch(/200/)
  })

  it('limits the note to 1000 characters', () => {
    expect(validateTodo('t', 'n'.repeat(1000), '')).toBeNull()
    expect(validateTodo('t', 'n'.repeat(1001), '')).toMatch(/1000/)
  })

  it('rejects malformed or impossible due dates', () => {
    expect(validateTodo('t', '', '2026-13-01')).toMatch(/date/i)
    expect(validateTodo('t', '', '2026-02-30')).toMatch(/date/i)
    expect(validateTodo('t', '', '31/12/2026')).toMatch(/date/i)
    expect(validateTodo('t', '', '2026-1-1')).toMatch(/date/i)
  })

  it('accepts a leap day', () => {
    expect(validateTodo('t', '', '2028-02-29')).toBeNull()
    expect(validateTodo('t', '', '2027-02-29')).toMatch(/date/i)
  })
})

describe('placeLabel', () => {
  it('omits a missing region', () => {
    expect(placeLabel({ name: 'Hà Nội', country: 'Việt Nam' })).toBe('Hà Nội, Việt Nam')
    expect(placeLabel({ name: 'Hà Nội', admin1: null, country: 'Việt Nam' })).toBe(
      'Hà Nội, Việt Nam',
    )
  })

  it('includes the region when present', () => {
    expect(placeLabel({ name: 'Springfield', admin1: 'Illinois', country: 'United States' })).toBe(
      'Springfield, Illinois, United States',
    )
  })

  it('skips a region equal to the name', () => {
    expect(placeLabel({ name: 'Hà Nội', admin1: 'Hà Nội', country: 'Việt Nam' })).toBe(
      'Hà Nội, Việt Nam',
    )
  })
})

describe('weatherLabel', () => {
  it('maps WMO codes', () => {
    expect(weatherLabel(0)).toBe('Clear')
    expect(weatherLabel(1)).toBe('Partly cloudy')
    expect(weatherLabel(2)).toBe('Partly cloudy')
    expect(weatherLabel(3)).toBe('Cloudy')
    expect(weatherLabel(45)).toBe('Fog')
    expect(weatherLabel(48)).toBe('Fog')
    expect(weatherLabel(53)).toBe('Drizzle')
    expect(weatherLabel(63)).toBe('Rain')
    expect(weatherLabel(81)).toBe('Rain')
    expect(weatherLabel(75)).toBe('Snow')
    expect(weatherLabel(86)).toBe('Snow')
    expect(weatherLabel(95)).toBe('Thunderstorm')
    expect(weatherLabel(99)).toBe('Thunderstorm')
  })

  it('falls back for unknown codes', () => {
    expect(weatherLabel(42)).toBe('Unknown')
  })
})

describe('slideName', () => {
  it('uses the exact display names', () => {
    expect(slideName('overview')).toBe('Overview')
    expect(slideName('details')).toBe('Details')
    expect(slideName('deck')).toBe('Buttons')
    expect(slideName('agenda')).toBe('Calendar & to-dos')
  })
})

describe('canMove', () => {
  const t = [
    { done: false, order: 0 },
    { done: false, order: 1 },
    { done: true, order: 2 },
    { done: true, order: 3 },
  ]
  it('allows moves within a group', () => {
    expect(canMove(t, 0, 1)).toBe(true)
    expect(canMove(t, 1, -1)).toBe(true)
    expect(canMove(t, 3, -1)).toBe(true)
  })
  it('refuses moves across the open/done boundary', () => {
    expect(canMove(t, 1, 1)).toBe(false)
    expect(canMove(t, 2, -1)).toBe(false)
  })
  it('refuses moves past the ends or from invalid indexes', () => {
    expect(canMove(t, 0, -1)).toBe(false)
    expect(canMove(t, 3, 1)).toBe(false)
    expect(canMove(t, 9, -1)).toBe(false)
  })
})
