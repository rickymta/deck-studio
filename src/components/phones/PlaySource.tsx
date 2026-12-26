import { invoke } from '@tauri-apps/api/core'
import { useEffect, useState } from 'react'
import {
  BROWSER_NAME,
  browsersNote,
  sourceText,
  type PhoneAudio,
  type TabBrowser,
} from '../../lib/phoneAudio'
import Button from '../ui/Button'
import type { Run } from './PhoneCard'

/** What phones play: the whole computer, or one tab of a browser. */
export default function PlaySource({ audio, run }: { audio: PhoneAudio; run: Run }) {
  const [browsers, setBrowsers] = useState<TabBrowser[]>([])
  useEffect(() => {
    let active = true
    // Without the list the default browser is offered.
    invoke<TabBrowser[]>('tab_browsers')
      .then((found) => active && setBrowsers(found))
      .catch(() => {})
    return () => {
      active = false
    }
  }, [])

  const note = browsersNote(browsers)
  return (
    <div className="space-y-3 text-sm">
      <p>{sourceText(audio)}</p>
      {audio.tabShared ? (
        <div className="flex flex-wrap items-center gap-3">
          <Button onClick={() => void run(invoke('stop_tab'))}>Stop sending the tab</Button>
          {audio.listeners.length === 0 && (
            <span className="text-warn">No phone is playing it yet. Turn on Speaker above.</span>
          )}
        </div>
      ) : (
        <>
          <p className="text-muted">
            Phones can play only one tab instead, not the rest of the computer. Pick the browser the
            tab is in.
          </p>
          <div className="flex flex-wrap items-center gap-3">
            {browsers.map((b) => (
              <Button
                key={b.id}
                disabled={!b.sharesTabSound}
                onClick={() => void run(invoke('open_tab_page', { browser: b.id }))}
              >
                Open in {BROWSER_NAME[b.id]}
              </Button>
            ))}
            {!browsers.some((b) => b.sharesTabSound) && (
              <Button onClick={() => void run(invoke('open_tab_page', { browser: null }))}>
                Open in the default browser
              </Button>
            )}
            {note && <span className="text-muted">{note}</span>}
          </div>
        </>
      )}
    </div>
  )
}
