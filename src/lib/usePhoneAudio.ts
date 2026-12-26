import { invoke } from '@tauri-apps/api/core'
import { useCallback, useEffect, useRef, useState } from 'react'
import type { PhoneAudio } from './phoneAudio'

const POLL_MS = 1500

/** Who hears this computer, read again and again while `active`. */
export function usePhoneAudio(active: boolean) {
  const [audio, setAudio] = useState<PhoneAudio | null>(null)
  const [failure, setFailure] = useState<string | null>(null)
  const mounted = useRef(true)

  const refresh = useCallback(
    () =>
      invoke<PhoneAudio>('phone_audio')
        .then((next) => {
          if (!mounted.current) return
          setAudio(next)
          setFailure(null)
        })
        .catch((e: unknown) => {
          if (mounted.current) setFailure(String(e))
        }),
    [],
  )
  useEffect(() => {
    mounted.current = true
    return () => {
      mounted.current = false
    }
  }, [])
  useEffect(() => {
    if (!active) return
    void refresh()
    const timer = setInterval(() => void refresh(), POLL_MS)
    return () => clearInterval(timer)
  }, [active, refresh])
  return { audio, failure, refresh }
}
