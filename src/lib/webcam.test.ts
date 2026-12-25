import { describe, expect, it } from 'vitest'
import type { DeviceView } from './pairing'
import {
  frameRateOptions,
  phones,
  receivedText,
  resolutionOptions,
  shownSettings,
  withResolution,
  type WebcamSettings,
  type WebcamSource,
} from './webcam'

const settings: WebcamSettings = {
  width: 1280,
  height: 720,
  fps: 30,
  bitrate: 4_000_000,
  facing: 'back',
  mirror: true,
}
const source: WebcamSource = {
  deviceId: 'b',
  name: 'Pixel',
  width: 1280,
  height: 720,
  fps: 29,
  facing: 'back',
}
const device = (deviceId: string, name: string, connected: boolean): DeviceView => ({
  deviceId,
  name,
  connected,
  pairedAt: 0,
  lastSeen: null,
})

describe('webcam', () => {
  it('offers the connected phones and the one that sends', () => {
    const devices = [device('c', 'Nokia', false), device('b', 'Pixel', true)]
    expect(phones([...devices, device('a', 'Galaxy', true)], null)).toEqual([
      { deviceId: 'a', name: 'Galaxy' },
      { deviceId: 'b', name: 'Pixel' },
    ])
    expect(phones([device('b', 'Pixel', false)], source)).toEqual([
      { deviceId: 'b', name: 'Pixel' },
    ])
    expect(phones([], source)).toEqual([{ deviceId: 'b', name: 'Pixel' }])
    expect(phones([], null)).toEqual([])
  })

  it('changes the bitrate with the resolution', () => {
    expect(withResolution(settings, '1920x1080')).toEqual({
      ...settings,
      width: 1920,
      height: 1080,
      bitrate: 8_000_000,
    })
    expect(withResolution(settings, 'huge')).toBe(settings)
  })

  it('always offers what is set', () => {
    const values = (options: { value: string }[]) => options.map((o) => o.value)
    expect(values(resolutionOptions(settings))).toEqual(['640x480', '1280x720', '1920x1080'])
    expect(values(frameRateOptions(settings))).toEqual(['15', '24', '30'])
    const odd = { ...settings, width: 960, height: 540, fps: 20 }
    expect(values(resolutionOptions(odd))).toContain('960x540')
    expect(values(frameRateOptions(odd))).toContain('20')
  })

  it('shows the camera that the phone uses', () => {
    expect(shownSettings(settings, null)).toEqual(settings)
    expect(shownSettings(settings, { ...source, facing: null })).toEqual(settings)
    expect(shownSettings(settings, { ...source, facing: 'front' })).toEqual({
      ...settings,
      facing: 'front',
    })
  })

  it('says what arrives', () => {
    expect(receivedText(source)).toBe('Receiving 1280 × 720, 29 pictures per second')
    expect(receivedText({ ...source, width: 0, height: 0, fps: 0 })).toBe(
      'Connected, waiting for the picture',
    )
  })
})
