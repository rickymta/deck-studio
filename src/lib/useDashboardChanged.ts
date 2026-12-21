import { listen } from '@tauri-apps/api/event'
import { useEffect, useRef } from 'react'
import type { DashboardChanged } from './dashboard'

/** Calls `reload` on mount and on every `dashboard-changed` event of the given kinds. */
export function useDashboardChanged(
  kinds: DashboardChanged['kind'][],
  reload: () => void,
  onError?: (message: string) => void,
) {
  const reloadRef = useRef(reload)
  const errorRef = useRef(onError)
  useEffect(() => {
    reloadRef.current = reload
    errorRef.current = onError
  })
  const key = kinds.join(',')
  useEffect(() => {
    let active = true
    let unlisten: (() => void) | undefined
    const wanted = key.split(',')
    listen<DashboardChanged>('dashboard-changed', (event) => {
      if (wanted.includes(event.payload.kind)) reloadRef.current()
    })
      .then((fn) => {
        if (active) unlisten = fn
        else fn()
      })
      .catch((e: unknown) => {
        console.error('dashboard-changed listener failed', e)
        if (active) errorRef.current?.(`Live updates unavailable: ${String(e)}`)
      })
    reloadRef.current()
    return () => {
      active = false
      unlisten?.()
    }
  }, [key])
}
