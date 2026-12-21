import { describe, expect, it } from 'vitest'
import {
  applyAlertsDraft,
  canMove,
  canToggle,
  formatDue,
  moveSlide,
  placeLabel,
  slideName,
  sortTodos,
  validateAlerts,
  validateTodo,
  weatherLabel,
  type AlertSettings,
  type SlideSetting,
} from './dashboard'

const slides = (...flags: boolean[]): SlideSetting[] => {
  const ids = ['details', 'deck', 'agenda'] as const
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
    const s = slides(true, true, true)
    expect(moveSlide(s, 0, 1).map((x) => x.id)).toEqual(['deck', 'details', 'agenda'])
    expect(moveSlide(s, 2, -1).map((x) => x.id)).toEqual(['details', 'agenda', 'deck'])
  })

  it('is a no-op at the edges', () => {
    const s = slides(true, true, true)
    expect(moveSlide(s, 0, -1)).toEqual(s)
    expect(moveSlide(s, 2, 1)).toEqual(s)
    expect(moveSlide(s, 9, 1)).toEqual(s)
  })

  it('does not mutate the input', () => {
    const s = slides(true, true, true)
    moveSlide(s, 0, 1)
    expect(s[0].id).toBe('details')
  })
})

describe('canToggle', () => {
  it('refuses to turn off the last enabled slide', () => {
    expect(canToggle(slides(false, false, true), 2)).toBe(false)
  })

  it('allows turning off when another is enabled', () => {
    expect(canToggle(slides(true, false, true), 2)).toBe(true)
  })

  it('always allows turning a disabled slide on', () => {
    expect(canToggle(slides(false, false, true), 0)).toBe(true)
  })

  it('rejects an out-of-range index', () => {
    expect(canToggle(slides(true), 5)).toBe(false)
  })
})

describe('validateTodo', () => {
  it('accepts a valid todo', () => {
    expect(validateTodo('Buy milk', '', '', '')).toBeNull()
    expect(validateTodo('Buy milk', 'x', '2026-12-31', '')).toBeNull()
  })

  it('rejects an empty or blank title', () => {
    expect(validateTodo('', '', '', '')).toMatch(/title/i)
    expect(validateTodo('   ', '', '', '')).toMatch(/title/i)
  })

  it('allows a 200 character title and rejects 201', () => {
    expect(validateTodo('a'.repeat(200), '', '', '')).toBeNull()
    expect(validateTodo('a'.repeat(201), '', '', '')).toMatch(/200/)
  })

  it('limits the note to 1000 characters', () => {
    expect(validateTodo('t', 'n'.repeat(1000), '', '')).toBeNull()
    expect(validateTodo('t', 'n'.repeat(1001), '', '')).toMatch(/1000/)
  })

  it('rejects malformed or impossible due dates', () => {
    expect(validateTodo('t', '', '2026-13-01', '')).toMatch(/date/i)
    expect(validateTodo('t', '', '2026-02-30', '')).toMatch(/date/i)
    expect(validateTodo('t', '', '31/12/2026', '')).toMatch(/date/i)
    expect(validateTodo('t', '', '2026-1-1', '')).toMatch(/date/i)
  })

  it('accepts a leap day', () => {
    expect(validateTodo('t', '', '2028-02-29', '')).toBeNull()
    expect(validateTodo('t', '', '2027-02-29', '')).toMatch(/date/i)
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
    expect(slideName('details')).toBe('Computer stats')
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

describe('validateTodo with dueTime', () => {
  it('accepts date-only, date with time, and nothing', () => {
    expect(validateTodo('A', '', '', '')).toBeNull()
    expect(validateTodo('A', '', '2026-12-23', '')).toBeNull()
    expect(validateTodo('A', '', '2026-12-23', '14:30')).toBeNull()
  })

  it('rejects a time without a date', () => {
    expect(validateTodo('A', '', '', '14:30')).toBe('dueTime needs a due date')
  })

  it('rejects malformed times', () => {
    const msg = 'dueTime must be HH:MM (00:00–23:59)'
    expect(validateTodo('A', '', '2026-12-23', '24:00')).toBe(msg)
    expect(validateTodo('A', '', '2026-12-23', '9:5')).toBe(msg)
    expect(validateTodo('A', '', '2026-12-23', '12:60')).toBe(msg)
  })
})

describe('validateAlerts', () => {
  const ok: AlertSettings = {
    todoReminders: true,
    leadMinutes: 30,
    dayTime: '09:00',
    batteryAlerts: true,
    batteryFirst: 20,
    batterySecond: 10,
  }

  it('accepts the defaults', () => {
    expect(validateAlerts(ok)).toBeNull()
  })

  it('rejects an out-of-set lead', () => {
    expect(validateAlerts({ ...ok, leadMinutes: 45 as never })).toBe(
      'leadMinutes must be one of 5, 15, 30, 60, 120',
    )
  })

  it('rejects a bad day time', () => {
    expect(validateAlerts({ ...ok, dayTime: '7:30' })).toBe('dayTime must be HH:MM')
  })

  it('rejects battery levels out of range or order', () => {
    const msg = 'battery levels must satisfy 5 ≤ warn again < warn at ≤ 50'
    expect(validateAlerts({ ...ok, batterySecond: 20 })).toBe(msg)
    expect(validateAlerts({ ...ok, batterySecond: 25 })).toBe(msg)
    expect(validateAlerts({ ...ok, batteryFirst: 51 })).toBe(msg)
    expect(validateAlerts({ ...ok, batterySecond: 4 })).toBe(msg)
    expect(validateAlerts({ ...ok, batteryFirst: 20.5 })).toBe(msg)
  })
})

describe('formatDue', () => {
  it('joins date and time', () => {
    expect(formatDue('2026-12-23', '14:30')).toBe('2026-12-23 14:30')
  })
  it('shows the date alone without a time', () => {
    expect(formatDue('2026-12-23', null)).toBe('2026-12-23')
    expect(formatDue('2026-12-23', undefined)).toBe('2026-12-23')
    expect(formatDue('2026-12-23', '')).toBe('2026-12-23')
  })
  it('is empty without a date', () => {
    expect(formatDue(null, null)).toBe('')
  })
})

describe('applyAlertsDraft', () => {
  const base: AlertSettings = {
    todoReminders: true,
    leadMinutes: 30,
    dayTime: '09:00',
    batteryAlerts: true,
    batteryFirst: 20,
    batterySecond: 10,
  }

  it('does not save an invalid linked pair and keeps the error until the draft is valid', () => {
    const a = applyAlertsDraft(base, { batterySecond: 30 })
    expect(a.save).toBeNull()
    expect(a.error).toBe(validateAlerts(a.draft))
    // Raising "warn at" makes the draft valid as a whole: it carries the 30 the field shows.
    const b = applyAlertsDraft(a.draft, { batteryFirst: 40 })
    expect(b.error).toBeNull()
    expect(b.save).toEqual({ ...base, batteryFirst: 40, batterySecond: 30 })
  })

  it('treats a cleared or half-typed number as invalid', () => {
    const r = applyAlertsDraft(base, { batteryFirst: NaN })
    expect(r.save).toBeNull()
    expect(r.error).not.toBeNull()
  })

  it('treats an empty time as invalid', () => {
    expect(applyAlertsDraft(base, { dayTime: '' }).save).toBeNull()
  })

  it('saves a valid single edit', () => {
    expect(applyAlertsDraft(base, { leadMinutes: 60 }).save).toEqual({ ...base, leadMinutes: 60 })
  })
})
