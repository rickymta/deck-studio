import { describe, expect, it } from 'vitest'
import { trackPosition, type MediaTrack } from './preview'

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
