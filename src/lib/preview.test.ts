import { describe, expect, it } from 'vitest'
import { recentMax, shouldPoll, trackPosition, type MediaTrack, type StatsPoint } from './preview'

const track: MediaTrack = {
  app: 'Player',
  title: 'Song',
  artist: 'Artist',
  album: 'Album',
  playing: true,
  positionMs: 10_000,
  durationMs: 60_000,
  at: 1_000_000,
  art: null,
}

describe('trackPosition', () => {
  it('moves on while playing, up to the end', () => {
    expect(trackPosition(track, 1_005_000)).toBe(15_000)
    expect(trackPosition(track, 1_900_000)).toBe(60_000)
  })

  it('stays put while paused or when the clock is behind the reading', () => {
    expect(trackPosition({ ...track, playing: false }, 1_005_000)).toBe(10_000)
    expect(trackPosition(track, 999_000)).toBe(10_000)
  })

  it('has no end when the duration is unknown', () => {
    expect(trackPosition({ ...track, durationMs: 0 }, 1_005_000)).toBe(15_000)
  })
})

describe('recentMax', () => {
  const at = (t: number, downBps: number | null): StatsPoint => ({
    t,
    cpuLoadPct: null,
    gpuLoadPct: null,
    cpuTempC: null,
    gpuTempC: null,
    ramPct: null,
    downBps,
    upBps: null,
  })
  const down = (p: StatsPoint) => p.downBps

  it('ignores a peak older than the span', () => {
    const history = [at(0, 9_000_000), at(50_000, 300), at(60_000, 200), at(70_000, null)]
    expect(recentMax(history, down, 20_000)).toBe(300)
    expect(recentMax(history, down, 70_000)).toBe(9_000_000)
  })

  it('is 0 without readings', () => {
    expect(recentMax([], down, 20_000)).toBe(0)
    expect(recentMax([at(0, null)], down, 20_000)).toBe(0)
  })
})

describe('shouldPoll', () => {
  const seen = { active: true, windowShown: true, documentVisible: true }

  it('polls while the open section can be seen', () => {
    expect(shouldPoll(seen)).toBe(true)
  })

  it('stops when the section, the window or the document is hidden', () => {
    expect(shouldPoll({ ...seen, active: false })).toBe(false)
    expect(shouldPoll({ ...seen, windowShown: false })).toBe(false)
    expect(shouldPoll({ ...seen, documentVisible: false })).toBe(false)
  })
})
