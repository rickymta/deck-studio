import { useEffect, useState } from 'react'
import type { DeckConfig } from './deck'
import { getDeck } from './deckApi'
import { previewData } from './panelApi'
import { shouldPoll, type PreviewData, type PreviewPayload } from './preview'
import { useWindowShown } from './useWindowShown'

const POLL_MS = 2000
const TICK_MS = 1000

const NOTHING_YET: PreviewPayload = {
  agentName: '',
  stats: null,
  history: [],
  weather: null,
  todos: [],
  media: null,
  procs: null,
  phoneBattery: null,
}

/** Live data for the page preview, refreshed only while `active` and the window is on screen. */
export function usePreviewData(active: boolean): PreviewData {
  const [payload, setPayload] = useState(NOTHING_YET)
  const [deck, setDeck] = useState<DeckConfig | null>(null)
  const [now, setNow] = useState(() => Date.now())
  const polling = shouldPoll({ active, ...useWindowShown() })

  useEffect(() => {
    if (!polling) return
    let current = true
    let busy = false
    // The deck changes only in the Buttons section, so once per activation is enough.
    let deckLoaded = false
    const loadDeck = () =>
      getDeck()
        .then((next) => {
          deckLoaded = true
          if (current) setDeck(next)
        })
        .catch((e: unknown) => console.error('cannot load the deck for the preview', e))
    const loadPayload = () =>
      previewData()
        .then((next) => {
          if (current) setPayload(next)
        })
        // The last good data stays on screen; the next poll tries again.
        .catch((e: unknown) => console.error('cannot read the preview data', e))
    const poll = () => {
      if (busy) return
      busy = true
      void Promise.all([loadPayload(), deckLoaded ? null : loadDeck()]).then(() => {
        busy = false
      })
    }
    const tick = () => setNow(Date.now())
    tick()
    poll()
    const pollTimer = setInterval(poll, POLL_MS)
    const tickTimer = setInterval(tick, TICK_MS)
    return () => {
      current = false
      clearInterval(pollTimer)
      clearInterval(tickTimer)
    }
  }, [polling])

  return { ...payload, deck, now }
}
