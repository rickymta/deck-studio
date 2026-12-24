/** Colour of a temperature by the phone app's limits: green, amber from 75 °C, red from 90 °C. */
export function tempColor(c: number | null): string {
  if (c === null) return 'var(--color-muted)'
  if (c >= 90) return 'var(--color-danger)'
  if (c >= 75) return 'var(--color-temp-warm)'
  return 'var(--color-temp-ok)'
}
