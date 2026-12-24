// Reads widget options; one that is absent or of the wrong type means its default.

type Options = Record<string, unknown>

export const flag = (options: Options, key: string, fallback: boolean): boolean =>
  typeof options[key] === 'boolean' ? options[key] : fallback

export const text = (options: Options, key: string): string =>
  typeof options[key] === 'string' ? options[key] : ''
