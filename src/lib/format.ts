// Text of the widgets, by the same rules as the phone app, so the preview and the phone agree.
// A reading that is missing shows as "—".

import type { Todo } from './dashboard'

const DASH = '—'
const MINUTE = 60_000
const HOUR = 60 * MINUTE
const DAY = 24 * HOUR

const two = (n: number) => String(n).padStart(2, '0')

/** At most one decimal: "21.8", "64". */
const short = (n: number) => String(Math.round(n * 10) / 10)

/** Bytes per second in steps of 1000: "850 B/s", "251 KB/s", "5.7 MB/s". */
export function fmtRate(bps: number | null): string {
  if (bps === null) return DASH
  // The limits are where rounding would show a full 1000 of the smaller unit.
  if (bps < 1000) return `${Math.floor(bps)} B/s`
  if (bps < 999_500) return `${Math.round(bps / 1000)} KB/s`
  if (bps < 999_950_000) return `${(bps / 1_000_000).toFixed(1)} MB/s`
  return `${(bps / 1_000_000_000).toFixed(2)} GB/s`
}

/** "21.8 / 64 GB" from MB; stays in MB while the total is under 1 GB. */
export function fmtGb(usedMb: number | null, totalMb: number | null): string {
  if (usedMb === null || totalMb === null) return DASH
  if (totalMb < 1024) return `${usedMb} / ${totalMb} MB`
  return `${short(usedMb / 1024)} / ${short(totalMb / 1024)} GB`
}

/** "612 / 931 GB", or "1.2 TB / 3.6 TB" for a disk of 1 TB and more. */
export function fmtDisk(usedGb: number, totalGb: number): string {
  if (totalGb < 1024) return `${usedGb} / ${totalGb} GB`
  const used = usedGb < 1024 ? `${usedGb} GB` : `${short(usedGb / 1024)} TB`
  return `${used} / ${short(totalGb / 1024)} TB`
}

export function fmtTemp(c: number | null): string {
  return c === null ? DASH : `${Math.round(c)}°C`
}

/** "12d 4h", "3h 05m", "4:59", "Done". */
export function fmtCountdown(targetMs: number, nowMs: number): string {
  const left = targetMs - nowMs
  if (left <= 0) return 'Done'
  if (left >= DAY) return `${Math.floor(left / DAY)}d ${Math.floor((left % DAY) / HOUR)}h`
  if (left >= HOUR) return `${Math.floor(left / HOUR)}h ${two(Math.floor((left % HOUR) / MINUTE))}m`
  return fmtDuration(left)
}

/** "2:51", "1:02:03". */
export function fmtDuration(ms: number): string {
  const s = Math.floor(ms / 1000)
  const minutes = Math.floor(s / 60)
  if (minutes < 60) return `${minutes}:${two(s % 60)}`
  return `${Math.floor(minutes / 60)}:${two(minutes % 60)}:${two(s % 60)}`
}

/** The time in an IANA zone, "07:00" or "7:00 AM"; null for an unknown zone. */
export function zoneTime(tz: string, nowMs: number, hour12: boolean): string | null {
  try {
    const text = new Intl.DateTimeFormat('en-US', {
      timeZone: tz,
      hour: hour12 ? 'numeric' : '2-digit',
      minute: '2-digit',
      hourCycle: hour12 ? 'h12' : 'h23',
    }).format(nowMs)
    return text.replace(/\s/g, ' ')
  } catch {
    return null
  }
}

/** "Due 31/12 16:30" from `YYYY-MM-DD` and an optional `HH:MM`; empty without a date. */
export function fmtDue(due: string | null, time: string | null | undefined): string {
  if (!due) return ''
  const [, month, day] = due.split('-')
  return `Due ${day}/${month}${time ? ` ${time}` : ''}`
}

/** "Due 31/12 16:30 · first line of the note", with the parts there are. */
export function todoDetail(todo: Pick<Todo, 'due' | 'dueTime' | 'note'>): string {
  const note = todo.note
    .split('\n')
    .map((line) => line.trim())
    .find(Boolean)
  return [fmtDue(todo.due, todo.dueTime), note].filter(Boolean).join(' · ')
}

/** "updated 5 h ago" for weather more than three hours old, else null. */
export function updatedAgo(updatedAt: number, nowMs: number): string | null {
  const age = nowMs - updatedAt
  return age > 3 * HOUR ? `updated ${Math.floor(age / HOUR)} h ago` : null
}

/** Local calendar date of a time, `YYYY-MM-DD`. */
export function localDate(ms: number): string {
  const d = new Date(ms)
  return `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())}`
}

/** The 42 days (six weeks) of a month's calendar page, starting on the week's first day. */
export function monthDays(year: number, month: number, weekStart: 'mon' | 'sun'): Date[] {
  const first = new Date(year, month, 1).getDay()
  const lead = weekStart === 'sun' ? first : (first + 6) % 7
  return Array.from({ length: 42 }, (_, i) => new Date(year, month, 1 - lead + i))
}
