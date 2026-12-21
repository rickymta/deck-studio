import { invoke } from '@tauri-apps/api/core'
import { useCallback, useState } from 'react'
import { canToggle, moveSlide, slideName, type SlideSetting } from '../lib/dashboard'
import { useDashboardChanged } from '../lib/useDashboardChanged'
import Alert from './Alert'

const KINDS: ['slides'] = ['slides']

export default function SlideOrder() {
  const [slides, setSlides] = useState<SlideSetting[]>([])
  const [failure, setFailure] = useState<string | null>(null)
  const [loadError, setLoadError] = useState<string | null>(null)
  const [liveError, setLiveError] = useState<string | null>(null)

  const load = useCallback(() => {
    invoke<SlideSetting[]>('get_slides')
      .then((next) => {
        setSlides(next)
        setLoadError(null)
      })
      .catch((e: unknown) => setLoadError(String(e)))
  }, [])
  useDashboardChanged(KINDS, load, setLiveError)

  const save = (next: SlideSetting[]) => {
    invoke('set_slides', { slides: next })
      .then(() => {
        setSlides(next)
        setFailure(null)
      })
      .catch((e: unknown) => {
        setFailure(String(e))
        load()
      })
  }

  const toggle = (index: number) => {
    if (!canToggle(slides, index)) {
      setFailure('At least one slide must stay enabled.')
      return
    }
    save(slides.map((s, i) => (i === index ? { ...s, enabled: !s.enabled } : s)))
  }

  return (
    <section className="mt-8">
      <h2 className="text-sm uppercase tracking-wide text-zinc-400">Phone slides</h2>
      <Alert message={failure} />
      <Alert message={loadError} />
      <Alert message={liveError} />
      <ul className="mt-2 divide-y divide-zinc-800">
        {slides.map((slide, i) => (
          <li key={slide.id} className="flex items-center gap-3 py-2">
            <label className="flex flex-1 items-center gap-2">
              <input
                type="checkbox"
                role="switch"
                checked={slide.enabled}
                onChange={() => toggle(i)}
              />
              {slideName(slide.id)}
            </label>
            <button
              type="button"
              aria-label={`Move ${slideName(slide.id)} up`}
              disabled={i === 0}
              onClick={() => save(moveSlide(slides, i, -1))}
              className="rounded border border-zinc-600 px-2 py-1 text-sm hover:bg-zinc-800 disabled:opacity-40"
            >
              ↑
            </button>
            <button
              type="button"
              aria-label={`Move ${slideName(slide.id)} down`}
              disabled={i === slides.length - 1}
              onClick={() => save(moveSlide(slides, i, 1))}
              className="rounded border border-zinc-600 px-2 py-1 text-sm hover:bg-zinc-800 disabled:opacity-40"
            >
              ↓
            </button>
          </li>
        ))}
      </ul>
    </section>
  )
}
