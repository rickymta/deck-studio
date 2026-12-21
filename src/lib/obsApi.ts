import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { useEffect, useState } from 'react'

export interface ObsSettings {
  enabled: boolean
  host: string
  port: number
  hasPassword: boolean
  passwordFallback: boolean
  settingsError: string | null
}

export type ObsState = 'disabled' | 'connecting' | 'connected' | 'authFailed' | 'unreachable'
export interface ObsStatus {
  state: ObsState
  detail?: string | null
}

export type ObsTestResult = { ok: true; version: string } | { ok: false; error: string }

export interface ObsLists {
  scenes: string[]
  inputs: string[]
  items: { scene: string; source: string }[]
}

export interface AudioStatus {
  available: boolean
  micAvailable: boolean
  volume: number
  muted: boolean
  micMuted: boolean
}

export const getObsSettings = () => invoke<ObsSettings>('get_obs_settings')
export const saveObsSettings = (enabled: boolean, host: string, port: number) =>
  invoke<void>('save_obs_settings', { enabled, host, port })
/** `null` clears the stored password. */
export const setObsPassword = (password: string | null) =>
  invoke<void>('set_obs_password', { password })
/** An empty `password` is omitted so the backend tests with the stored one. */
export const testObs = (enabled: boolean, host: string, port: number, password?: string) =>
  invoke<ObsTestResult>('test_obs', {
    enabled,
    host,
    port,
    ...(password ? { password } : {}),
  })
export const obsLists = () => invoke<ObsLists>('obs_lists')
export const obsStatus = () => invoke<ObsStatus>('obs_status')
export const audioStatus = () => invoke<AudioStatus>('audio_status')

export function statusLabel(s: ObsStatus | null): string {
  switch (s?.state) {
    case 'connected':
      return 'Connected'
    case 'connecting':
      return 'Connecting…'
    case 'authFailed':
      return 'Wrong password'
    case 'unreachable':
      return 'Unreachable'
    case 'disabled':
      return 'Disabled'
    default:
      return '…'
  }
}

/** Initial value from `initial()`, then live updates from `event`. Unlistens on unmount. */
export function useLive<T>(initial: () => Promise<T>, event: string): T | null {
  const [value, setValue] = useState<T | null>(null)
  useEffect(() => {
    let active = true
    let gotEvent = false
    let unlisten: (() => void) | undefined
    listen<T>(event, (e) => {
      gotEvent = true
      if (active) setValue(e.payload)
    })
      .then((fn) => {
        if (active) unlisten = fn
        else fn()
      })
      .catch((e: unknown) => console.error(`${event} listener failed`, e))
    initial()
      .then((v) => {
        if (active && !gotEvent) setValue(v)
      })
      .catch((e: unknown) => console.error(`${event} initial read failed`, e))
    return () => {
      active = false
      unlisten?.()
    }
  }, [initial, event])
  return value
}
