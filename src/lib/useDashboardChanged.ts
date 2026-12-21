import { listen } from '@tauri-apps/api/event'
import { useEffect, useRef } from 'react'
import type { DashboardChanged } from './dashboard'

/** Calls `reload` on mount and on every `dashboard-changed` event of the given kinds. */
export function useDashboardChanged(kinds: DashboardChanged['kind'][], reload: () => void) {
  const reloadRef = useRef(reload)
  useEffect(() => {
    reloadRef.current = reload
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
      .catch(() => {})
    reloadRef.current()
    return () => {
      active = false
      unlisten?.()
    }
  }, [key])
}
