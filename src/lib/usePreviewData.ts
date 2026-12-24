import { useEffect, useState } from 'react'
import type { DeckConfig } from './deck'
import { getDeck } from './deckApi'
import { previewData } from './panelApi'
import type { PreviewData, PreviewPayload } from './preview'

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

/** Live data for the page preview, refreshed only while `active`. */
export function usePreviewData(active: boolean): PreviewData {
  const [payload, setPayload] = useState(NOTHING_YET)
  const [deck, setDeck] = useState<DeckConfig | null>(null)
  const [now, setNow] = useState(() => Date.now())

  useEffect(() => {
    let mounted = true
    getDeck()
      .then((next) => {
        if (mounted) setDeck(next)
      })
      .catch((e: unknown) => console.error('cannot load the deck for the preview', e))
    return () => {
      mounted = false
    }
  }, [])

  useEffect(() => {
    if (!active) return
    let current = true
    let busy = false
    const poll = () => {
      if (busy) return
      busy = true
      previewData()
        .then((next) => {
          if (current) setPayload(next)
        })
        // The last good data stays on screen; the next poll tries again.
        .catch((e: unknown) => console.error('cannot read the preview data', e))
        .finally(() => {
          busy = false
        })
    }
    poll()
    const polling = setInterval(poll, POLL_MS)
    const ticking = setInterval(() => setNow(Date.now()), TICK_MS)
    return () => {
      current = false
      clearInterval(polling)
      clearInterval(ticking)
    }
  }, [active])

  return { ...payload, deck, now }
}
