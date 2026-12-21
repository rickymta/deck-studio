export type SlideId = 'overview' | 'details' | 'deck' | 'agenda'

export interface SlideSetting {
  id: SlideId
  enabled: boolean
}

export interface Todo {
  id: string
  title: string
  note: string
  due: string | null
  done: boolean
  order: number
}

export interface PlaceView {
  name: string
  country: string
  admin1: string | null
  lat: number
  lon: number
  timezone: string
}

export interface SavedPlace {
  name: string
  country: string
  lat: number
  lon: number
  timezone: string
}

export interface WeatherMessage {
  place: { name: string; country: string }
  current: { tempC: number; code: number; windKmh: number; isDay: boolean }
  daily: { date: string; code: number; maxC: number; minC: number }[]
  updatedAt: number
}

export interface DashboardChanged {
  kind: 'agenda' | 'slides' | 'place' | 'weather'
}

export const MAX_TITLE = 200
export const MAX_NOTE = 1000

/** Open items first, then by `order`. Returns a new array. */
export function sortTodos<T extends { done: boolean; order: number }>(t: T[]): T[] {
  return [...t].sort((a, b) => Number(a.done) - Number(b.done) || a.order - b.order)
}

/** True when swapping `index` with its neighbour stays inside the same open/done group. */
export function canMove<T extends { done: boolean }>(
  sorted: T[],
  index: number,
  dir: -1 | 1,
): boolean {
  const a = sorted[index]
  const b = sorted[index + dir]
  return a !== undefined && b !== undefined && a.done === b.done
}

export function moveSlide(s: SlideSetting[], index: number, dir: -1 | 1): SlideSetting[] {
  const target = index + dir
  if (index < 0 || index >= s.length || target < 0 || target >= s.length) return s
  const out = [...s]
  ;[out[index], out[target]] = [out[target], out[index]]
  return out
}

/** False when toggling would leave no enabled slide (or the index is invalid). */
export function canToggle(s: SlideSetting[], index: number): boolean {
  const item = s[index]
  if (!item) return false
  if (!item.enabled) return true
  return s.some((x, i) => i !== index && x.enabled)
}

function validDate(due: string): boolean {
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(due)
  if (!m) return false
  const [y, mo, d] = [Number(m[1]), Number(m[2]), Number(m[3])]
  const date = new Date(Date.UTC(y, mo - 1, d))
  return date.getUTCFullYear() === y && date.getUTCMonth() === mo - 1 && date.getUTCDate() === d
}

export function validateTodo(title: string, note: string, due: string): string | null {
  const t = title.trim()
  if (t.length === 0) return 'Title is required.'
  if (t.length > MAX_TITLE) return `Title must be at most ${MAX_TITLE} characters.`
  if (note.length > MAX_NOTE) return `Note must be at most ${MAX_NOTE} characters.`
  if (due !== '' && !validDate(due)) return 'Due date must be a valid date (YYYY-MM-DD).'
  return null
}

export function placeLabel(p: { name: string; admin1?: string | null; country: string }): string {
  const parts = [p.name]
  if (p.admin1 && p.admin1 !== p.name) parts.push(p.admin1)
  parts.push(p.country)
  return parts.join(', ')
}

export function weatherLabel(code: number): string {
  if (code === 0) return 'Clear'
  if (code === 1 || code === 2) return 'Partly cloudy'
  if (code === 3) return 'Cloudy'
  if (code === 45 || code === 48) return 'Fog'
  if (code >= 51 && code <= 57) return 'Drizzle'
  if ((code >= 61 && code <= 67) || (code >= 80 && code <= 82)) return 'Rain'
  if ((code >= 71 && code <= 77) || code === 85 || code === 86) return 'Snow'
  if (code >= 95 && code <= 99) return 'Thunderstorm'
  return 'Unknown'
}

const SLIDE_NAMES: Record<SlideId, string> = {
  overview: 'Overview',
  details: 'Details',
  deck: 'Buttons',
  agenda: 'Calendar & to-dos',
}

export function slideName(id: SlideId): string {
  return SLIDE_NAMES[id]
}

export function toSavedPlace(p: PlaceView): SavedPlace {
  return { name: p.name, country: p.country, lat: p.lat, lon: p.lon, timezone: p.timezone }
}
