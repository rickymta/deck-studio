// One attempt to pair a phone. The agent holds one pairing secret at a time, and the dialog can be
// closed or opened again before the agent has answered.

import { invoke } from '@tauri-apps/api/core'
import type { PairingView } from './pairing'

let newest = 0

export interface PairingSession {
  /** Null when it was cancelled first. */
  view: Promise<PairingView | null>
  /** Makes the secret worthless, unless a newer session has replaced it. */
  cancel: () => void
  /** The secret is used up: there is nothing left to cancel. */
  used: () => void
}

export function startPairing(): PairingSession {
  const me = ++newest
  let state: 'asked' | 'open' | 'over' = 'asked'
  const forget = () => {
    if (me === newest) invoke('cancel_pairing').catch(() => {})
  }
  const view = invoke<PairingView>('start_pairing').then((answer) => {
    if (state === 'over') {
      forget()
      return null
    }
    state = 'open'
    return answer
  })
  return {
    view,
    cancel: () => {
      if (state === 'open') forget()
      state = 'over'
    },
    used: () => {
      state = 'over'
    },
  }
}
