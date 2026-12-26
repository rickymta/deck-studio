import { useRef, useState } from 'react'
import { pluginCall } from './plugins'

/** While a slider moves, the settings are sent this often at most. */
const SEND_MS = 80

/**
 * The settings of a running plugin as the user last chose them, and how to change them.
 * `saved` is what the plugin reports; null while it does not run, which forgets the choice.
 */
export function usePluginSettings<T extends object>(
  id: string,
  saved: T | null,
  run: (command: Promise<unknown>) => Promise<boolean>,
): [T | null, (next: T) => void] {
  const [edit, setEdit] = useState<T | null>(null)
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined)
  if (saved === null && edit !== null) setEdit(null)

  const change = (next: T) => {
    setEdit(next)
    clearTimeout(timer.current)
    timer.current = setTimeout(() => {
      void run(pluginCall(id, 'settings', next)).then((ok) => {
        if (!ok) setEdit(null)
      })
    }, SEND_MS)
  }
  return [saved && (edit ?? saved), change]
}
