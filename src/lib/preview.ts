// Live data of the page preview: the JSON of the `preview_data` command, whose parts have
// the wire shapes of crates/deckstudio-core/src/protocol.rs.

import type { Todo, WeatherMessage } from './dashboard'
import type { DeckConfig } from './deck'
import type { OffPlugins } from './plugins'

export interface CpuStats {
  name: string
  loadPct: number | null
  clockMHz: number | null
  tempC: number | null
  powerW: number | null
  voltageV: number | null
  coreLoadPct: number[]
}

export interface GpuStats {
  name: string
  loadPct: number | null
  tempC: number | null
  hotspotC: number | null
  powerW: number | null
  vramUsedMB: number | null
  vramTotalMB: number | null
  clockMHz: number | null
}

export interface StatsSnapshot {
  t: number
  cpu: CpuStats
  gpu: GpuStats | null
  ram: { usedMB: number; totalMB: number }
  disks: { name: string; usedGB: number; totalGB: number }[]
  net: { downBps: number; upBps: number }
}

export interface StatsPoint {
  t: number
  cpuLoadPct: number | null
  gpuLoadPct: number | null
  cpuTempC: number | null
  gpuTempC: number | null
  ramPct: number | null
  downBps: number | null
  upBps: number | null
}

export interface ProcEntry {
  name: string
  cpuPct: number
  memMB: number
}

export interface ProcsMessage {
  byCpu: ProcEntry[]
  byMem: ProcEntry[]
}

export interface MediaTrack {
  app: string
  title: string
  artist: string
  album: string
  playing: boolean
  positionMs: number
  durationMs: number
  /** Agent clock (ms) when `positionMs` was read. */
  at: number
  /** Icon-store hash of the cover. */
  art: string | null
}

export type MediaMessage = { none: true } | MediaTrack

/** What `preview_data` answers. */
export interface PreviewPayload {
  agentName: string
  stats: StatsSnapshot | null
  history: StatsPoint[]
  weather: WeatherMessage | null
  todos: Todo[]
  media: MediaMessage | null
  procs: ProcsMessage | null
  phoneBattery: PhoneBattery | null
}

export interface PhoneBattery {
  pct: number
  charging: boolean
}

/** At or below this and not charging, it is shown in red, as on the phone. */
const LOW_BATTERY_PCT = 20

export const batteryLow = (battery: PhoneBattery) =>
  battery.pct <= LOW_BATTERY_PCT && !battery.charging

/** Everything a widget may draw. */
export interface PreviewData extends PreviewPayload {
  deck: DeckConfig | null
  now: number
  /** Parts of the app that are off: the buttons that belong to them are dimmed. */
  off?: OffPlugins
}

/** Where a track is at `now`: a playing one has moved on since it was read. */
export function trackPosition(track: MediaTrack, now: number): number {
  const moved = track.playing ? Math.max(0, now - track.at) : 0
  const position = track.positionMs + moved
  return track.durationMs > 0 ? Math.min(position, track.durationMs) : position
}

/** The highest reading in the last `spanMs` of the history, counted from its newest point. */
export function recentMax(
  history: StatsPoint[],
  pick: (point: StatsPoint) => number | null,
  spanMs: number,
): number {
  const from = (history.at(-1)?.t ?? 0) - spanMs
  return Math.max(0, ...history.filter((p) => p.t >= from).map((p) => pick(p) ?? 0))
}

/** Whether to ask for new data: only while someone can see the preview. */
export function shouldPoll(at: {
  /** The Pages section is the open one. */
  active: boolean
  windowShown: boolean
  documentVisible: boolean
}): boolean {
  return at.active && at.windowShown && at.documentVisible
}
