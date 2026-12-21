import { describe, expect, it } from 'vitest'
import {
  cancelRevoke,
  confirmRevoke,
  formatLastSeen,
  formatRemaining,
  requestRevoke,
  sortDevices,
} from './pairing'

describe('formatRemaining', () => {
  it('formats minutes and zero-padded seconds', () => {
    expect(formatRemaining(120_000)).toBe('2:00')
    expect(formatRemaining(65_000)).toBe('1:05')
    expect(formatRemaining(5_000)).toBe('0:05')
    expect(formatRemaining(1_000)).toBe('0:01')
  })

  it('rounds partial seconds up so it never shows 0:00 before expiry', () => {
    expect(formatRemaining(4_500)).toBe('0:05')
    expect(formatRemaining(1)).toBe('0:01')
  })

  it('reports expired at zero or below', () => {
    expect(formatRemaining(0)).toBe('expired')
    expect(formatRemaining(-1)).toBe('expired')
    expect(formatRemaining(-60_000)).toBe('expired')
  })
})

describe('formatLastSeen', () => {
  const now = 10_000_000_000

  it('says never for null', () => {
    expect(formatLastSeen(null, now)).toBe('never')
  })

  it('says just now under a minute, including future timestamps', () => {
    expect(formatLastSeen(now, now)).toBe('just now')
    expect(formatLastSeen(now - 59_999, now)).toBe('just now')
    expect(formatLastSeen(now + 5_000, now)).toBe('just now')
  })

  it('uses minutes under an hour', () => {
    expect(formatLastSeen(now - 60_000, now)).toBe('1 min ago')
    expect(formatLastSeen(now - 5 * 60_000, now)).toBe('5 min ago')
    expect(formatLastSeen(now - 59 * 60_000 - 59_000, now)).toBe('59 min ago')
  })

  it('uses hours under a day', () => {
    expect(formatLastSeen(now - 3_600_000, now)).toBe('1 h ago')
    expect(formatLastSeen(now - 2 * 3_600_000, now)).toBe('2 h ago')
    expect(formatLastSeen(now - 23 * 3_600_000 - 59 * 60_000, now)).toBe('23 h ago')
  })

  it('uses days from 24 hours', () => {
    expect(formatLastSeen(now - 86_400_000, now)).toBe('1 day ago')
    expect(formatLastSeen(now - 3 * 86_400_000, now)).toBe('3 days ago')
  })
})

describe('sortDevices', () => {
  const d = (id: string, connected: boolean, pairedAt: number) => ({ id, connected, pairedAt })

  it('puts connected first, then earliest paired', () => {
    const sorted = sortDevices([
      d('a', false, 1),
      d('b', true, 5),
      d('c', true, 2),
      d('e', false, 0),
    ])
    expect(sorted.map((x) => x.id)).toEqual(['c', 'b', 'e', 'a'])
  })

  it('does not mutate the input', () => {
    const input = [d('a', false, 2), d('b', true, 1)]
    sortDevices(input)
    expect(input.map((x) => x.id)).toEqual(['a', 'b'])
  })

  it('handles empty input', () => {
    expect(sortDevices([])).toEqual([])
  })
})

describe('revoke confirmation', () => {
  it('starts with nothing pending and a first click only arms the confirm step', () => {
    const armed = requestRevoke(null, 'dev-1')
    expect(armed).toBe('dev-1')
  })

  it('does not revoke unless the same device was armed first', () => {
    expect(confirmRevoke(null, 'dev-1')).toEqual({ pending: null, revoke: false })
    expect(confirmRevoke('dev-2', 'dev-1')).toEqual({ pending: 'dev-2', revoke: false })
  })

  it('revokes only on confirm of the armed device and then clears pending', () => {
    expect(confirmRevoke('dev-1', 'dev-1')).toEqual({ pending: null, revoke: true })
  })

  it('arming another device replaces the pending one; cancel clears', () => {
    expect(requestRevoke('dev-1', 'dev-2')).toBe('dev-2')
    expect(cancelRevoke()).toBeNull()
  })
})
