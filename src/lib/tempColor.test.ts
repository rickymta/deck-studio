import { describe, expect, it } from 'vitest'
import { tempColor } from './tempColor'

describe('tempColor', () => {
  it('goes from green over amber to red, like on the phone', () => {
    expect(tempColor(74.9)).toBe('var(--color-temp-ok)')
    expect(tempColor(75)).toBe('var(--color-temp-warm)')
    expect(tempColor(89.9)).toBe('var(--color-temp-warm)')
    expect(tempColor(90)).toBe('var(--color-danger)')
  })

  it('is muted when the temperature is unknown', () => {
    expect(tempColor(null)).toBe('var(--color-muted)')
  })
})
