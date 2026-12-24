import { listen } from '@tauri-apps/api/event'
import { useEffect, useState, useSyncExternalStore } from 'react'

function subscribeVisibility(onChange: () => void) {
  document.addEventListener('visibilitychange', onChange)
  return () => document.removeEventListener('visibilitychange', onChange)
}

const isDocumentVisible = () => document.visibilityState === 'visible'

/**
 * Whether the user can see the window. On Windows the page may stay `visible` while its window
 * is hidden in the tray, so the agent also reports it with `window-shown` events. The window
 * is shown at startup, hence the initial `true`.
 */
export function useWindowShown(): { windowShown: boolean; documentVisible: boolean } {
  const documentVisible = useSyncExternalStore(subscribeVisibility, isDocumentVisible)
  const [windowShown, setWindowShown] = useState(true)
  useEffect(() => {
    let active = true
    let unlisten: (() => void) | undefined
    listen<boolean>('window-shown', (event) => setWindowShown(event.payload))
      .then((fn) => {
        if (active) unlisten = fn
        else fn()
      })
      .catch((e: unknown) => console.error('window-shown listener failed', e))
    return () => {
      active = false
      unlisten?.()
    }
  }, [])
  return { windowShown, documentVisible }
}
