// The preview window of the webcam: mirrors src-tauri/src/webcam_preview.rs and the `preview` call
// in protocol/PLUGINS.md.

import { invoke } from '@tauri-apps/api/core'

/** Label of the window (`WINDOW` of the agent). */
export const PREVIEW_WINDOW = 'webcam-preview'

export const showPreview = () => invoke<void>('show_webcam_preview')
/** Whether the window opens by itself when a camera starts. */
export const previewAuto = () => invoke<boolean>('webcam_preview_auto')
export const setPreviewAuto = (on: boolean) => invoke<void>('set_webcam_preview_auto', { on })

/** The answer of the plugin; null when there is nothing new. */
export type PreviewAnswer = { number: number; image: string | null } | null

/** 15 pictures per second. */
const PAUSE_MS = 1000 / 15
/** The plugin may be starting again. */
const RETRY_MS = 1000

const wait = (ms: number) => new Promise<void>((done) => setTimeout(done, Math.max(0, ms)))

/**
 * Asks for one picture after the other until `signal` is aborted. `show` gets each as a URL, or
 * null when there is none.
 */
export async function followPreview(
  ask: (seen: number | null) => Promise<PreviewAnswer>,
  show: (url: string | null) => void,
  signal: AbortSignal,
): Promise<void> {
  let seen: number | null = null
  while (!signal.aborted) {
    const asked = Date.now()
    try {
      const answer = await ask(seen)
      if (signal.aborted) return
      if (answer) {
        seen = answer.number
        show(answer.image && `data:image/jpeg;base64,${answer.image}`)
      }
      await wait(asked + PAUSE_MS - Date.now())
    } catch {
      if (signal.aborted) return
      seen = null
      show(null)
      await wait(RETRY_MS)
    }
  }
}
