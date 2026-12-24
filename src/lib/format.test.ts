import { describe, expect, it } from 'vitest'
import {
  fmtCountdown,
  fmtDisk,
  fmtDue,
  fmtDuration,
  fmtGb,
  fmtRate,
  fmtTemp,
  localDate,
  monthDays,
  todoDetail,
  updatedAgo,
  zoneTime,
} from './format'

const MIN = 60_000
const HOUR = 60 * MIN
const DAY = 24 * HOUR
const t0 = Date.UTC(2026, 11, 24, 9, 0)

describe('format', () => {
  it('fmtRate picks the unit', () => {
    expect(fmtRate(null)).toBe('—')
    expect(fmtRate(850)).toBe('850 B/s')
    expect(fmtRate(251_000)).toBe('251 KB/s')
    expect(fmtRate(5_700_000)).toBe('5.7 MB/s')
    expect(fmtRate(1_250_000_000)).toBe('1.25 GB/s')
  })

  it('fmtRate never shows a full next unit', () => {
    expect(fmtRate(999_600)).toBe('1.0 MB/s')
    expect(fmtRate(999_960_000)).toBe('1.00 GB/s')
  })

  it('fmtGb shows used / total', () => {
    expect(fmtGb(22_323, 65_536)).toBe('21.8 / 64 GB')
    expect(fmtGb(512, 768)).toBe('512 / 768 MB')
    expect(fmtGb(null, 65_536)).toBe('—')
    expect(fmtGb(1024, null)).toBe('—')
  })

  it('fmtDisk moves to TB from 1024 GB', () => {
    expect(fmtDisk(612, 931)).toBe('612 / 931 GB')
    expect(fmtDisk(720, 4096)).toBe('720 GB / 4 TB')
    expect(fmtDisk(1240, 3726)).toBe('1.2 TB / 3.6 TB')
  })

  it('fmtTemp rounds to whole degrees', () => {
    expect(fmtTemp(52.6)).toBe('53°C')
    expect(fmtTemp(null)).toBe('—')
  })

  it('fmtCountdown', () => {
    expect(fmtCountdown(t0 + 12 * DAY + 4 * HOUR, t0)).toBe('12d 4h')
    expect(fmtCountdown(t0 + 3 * HOUR + 5 * MIN, t0)).toBe('3h 05m')
    expect(fmtCountdown(t0 + 4 * MIN + 59_000, t0)).toBe('4:59')
    expect(fmtCountdown(t0 - 1, t0)).toBe('Done')
    expect(fmtCountdown(t0, t0)).toBe('Done')
  })

  it('fmtDuration', () => {
    expect(fmtDuration(171_000)).toBe('2:51')
    expect(fmtDuration(0)).toBe('0:00')
    expect(fmtDuration(HOUR + 2 * MIN + 3000)).toBe('1:02:03')
  })

  it('zoneTime', () => {
    expect(zoneTime('Nope/Zone', t0, false)).toBeNull()
    expect(zoneTime('', t0, false)).toBeNull()
    expect(zoneTime('Asia/Ho_Chi_Minh', Date.UTC(2027, 0, 1, 0, 0), false)).toBe('07:00')
    expect(zoneTime('Asia/Ho_Chi_Minh', Date.UTC(2027, 0, 1, 0, 0), true)).toBe('7:00 AM')
    expect(zoneTime('UTC', Date.UTC(2027, 0, 1, 0, 5), false)).toBe('00:05')
  })

  it('fmtDue is day/month like on the phone', () => {
    expect(fmtDue('2026-12-31', '16:30')).toBe('Due 31/12 16:30')
    expect(fmtDue('2027-01-05', undefined)).toBe('Due 05/01')
    expect(fmtDue(null, null)).toBe('')
  })

  it('updatedAgo speaks up after three hours, like the phone', () => {
    expect(updatedAgo(t0, t0)).toBeNull()
    expect(updatedAgo(t0 - 3 * HOUR, t0)).toBeNull()
    expect(updatedAgo(t0 - 3 * HOUR - 1, t0)).toBe('updated 3 h ago')
    expect(updatedAgo(t0 - 26 * HOUR, t0)).toBe('updated 26 h ago')
    expect(updatedAgo(t0 + MIN, t0)).toBeNull()
  })

  it('todoDetail joins the due date and the first line of the note', () => {
    expect(todoDetail({ due: '2026-12-31', dueTime: '16:30', note: '\n  a note \nmore' })).toBe(
      'Due 31/12 16:30 · a note',
    )
    expect(todoDetail({ due: null, note: 'call back' })).toBe('call back')
    expect(todoDetail({ due: '2026-12-31', note: ' ' })).toBe('Due 31/12')
    expect(todoDetail({ due: null, note: '' })).toBe('')
  })

  it('monthDays is always six weeks from the chosen first weekday', () => {
    // 1 December 2026 is a Tuesday.
    const mon = monthDays(2026, 11, 'mon')
    expect(mon).toHaveLength(42)
    expect(localDate(mon[0].getTime())).toBe('2026-11-30')
    expect(localDate(mon[41].getTime())).toBe('2027-01-10')
    expect(localDate(monthDays(2026, 11, 'sun')[0].getTime())).toBe('2026-11-29')
    // 1 February 2026 is a Sunday: no leading days when weeks start on Sunday.
    expect(localDate(monthDays(2026, 1, 'sun')[0].getTime())).toBe('2026-02-01')
    expect(localDate(monthDays(2026, 1, 'mon')[0].getTime())).toBe('2026-01-26')
  })
})
