import { describe, expect, it } from 'vitest'
import { browsersNote, listenerName, sourceText, type PhoneAudio } from './phoneAudio'

const audio: PhoneAudio = {
  supported: true,
  error: null,
  listeners: [],
  idlePhones: [],
  browser: null,
  tabShared: false,
}

describe('phoneAudio', () => {
  it('names listeners', () => {
    const phone = { kind: 'phone', id: 1, deviceId: 'd', name: 'Pixel', volume: 100 } as const
    expect(listenerName(phone)).toBe('Pixel')
    expect(listenerName({ kind: 'browser', id: 2, ip: '192.168.1.5' })).toBe(
      'Browser at 192.168.1.5',
    )
  })

  it('says which browsers cannot send a tab', () => {
    const chrome = { id: 'chrome', sharesTabSound: true } as const
    expect(browsersNote([chrome])).toBeNull()
    expect(browsersNote([chrome, { id: 'firefox', sharesTabSound: false }])).toBe(
      'Firefox cannot share the sound of a tab yet.',
    )
  })

  it('says what is heard', () => {
    expect(sourceText(audio)).toBe('Playing: everything this computer plays')
    expect(sourceText({ ...audio, tabShared: true })).toBe('Playing: one browser tab')
  })
})
