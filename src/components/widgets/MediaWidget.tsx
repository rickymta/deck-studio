import { useEffect, useState } from 'react'
import { iconDataUrl } from '../../lib/deckApi'
import { fmtDuration } from '../../lib/format'
import type { Widget } from '../../lib/panel'
import { trackPosition, type MediaTrack, type PreviewData } from '../../lib/preview'
import Bar from './Bar'
import WidgetCard, { WidgetLabel } from './WidgetCard'

/** The cover picture, or a note on a tile while there is none. */
function Cover({ art, className }: { art: string | null; className: string }) {
  const [loaded, setLoaded] = useState<{ art: string; url: string } | null>(null)
  useEffect(() => {
    if (!art) return
    let active = true
    iconDataUrl(art)
      .then((url) => {
        if (active) setLoaded({ art, url })
      })
      .catch((e: unknown) => console.error('cannot load the cover', e))
    return () => {
      active = false
    }
  }, [art])

  const shape = `aspect-square shrink-0 rounded-[min(7cqmin,16px)] ${className}`
  if (art && loaded?.art === art) {
    return <img src={loaded.url} alt="" draggable={false} className={`object-cover ${shape}`} />
  }
  return (
    <div className={`grid place-items-center bg-line/60 text-muted ${shape}`}>
      <svg viewBox="0 0 24 24" aria-hidden className="size-[40%]">
        <path
          d="M9 17.5V6l10-2v11.5"
          fill="none"
          stroke="currentColor"
          strokeWidth={1.6}
          strokeLinejoin="round"
        />
        <circle cx={6.5} cy={17.5} r={2.5} fill="currentColor" />
        <circle cx={16.5} cy={15.5} r={2.5} fill="currentColor" />
      </svg>
    </div>
  )
}

const GLYPHS = {
  prev: 'M17 6v12l-9-6zM6 6h2v12H6z',
  next: 'M7 6v12l9-6zM16 6h2v12h-2z',
  play: 'M8 5v14l11-7z',
  pause: 'M7 5h3.5v14H7zM13.5 5H17v14h-3.5z',
}

function Transport({ playing }: { playing: boolean }) {
  const round = 'grid place-items-center rounded-full'
  const glyph = (name: keyof typeof GLYPHS) => (
    <svg viewBox="0 0 24 24" fill="currentColor" className="size-[52%]">
      <path d={GLYPHS[name]} />
    </svg>
  )
  return (
    <div aria-hidden className="flex items-center gap-[0.35em] text-[min(17cqh,13cqw,56px)]">
      <span className={`${round} size-[0.76em] border border-line bg-white/5`}>
        {glyph('prev')}
      </span>
      <span className={`${round} size-[1em] bg-media text-bg`}>
        {glyph(playing ? 'pause' : 'play')}
      </span>
      <span className={`${round} size-[0.76em] border border-line bg-white/5`}>
        {glyph('next')}
      </span>
    </div>
  )
}

function Progress({ track, now }: { track: MediaTrack; now: number }) {
  const position = trackPosition(track, now)
  const known = track.durationMs > 0
  return (
    <div className="w-full">
      <Bar
        value={known ? position / track.durationMs : 0}
        color="var(--color-media)"
        className="h-[clamp(3px,1.6cqmin,5px)]"
      />
      <div className="mt-[1.5cqmin] flex justify-between text-[clamp(8px,4.6cqmin,13px)] leading-none tabular-nums text-muted">
        <span>{fmtDuration(position)}</span>
        <span>{known ? fmtDuration(track.durationMs) : '—'}</span>
      </div>
    </div>
  )
}

export default function MediaWidget({ widget, data }: { widget: Widget; data: PreviewData }) {
  const track = data.media && !('none' in data.media) ? data.media : null
  const tall = widget.h > widget.w
  const by = track && [track.artist, track.album].filter(Boolean).join(' · ')
  return (
    <WidgetCard
      className={tall ? 'items-center gap-[3cqh] text-center' : 'flex-row! items-center gap-[4cqw]'}
    >
      <Cover
        art={track?.art ?? null}
        className={
          tall ? 'w-[min(86cqw,48cqh)]' : 'w-[min(100cqh-2*clamp(7px,7cqmin,18px)-2px,40cqw)]'
        }
      />
      <div
        className={`flex min-w-0 flex-1 flex-col justify-center gap-[min(4.5cqh,18px)] ${tall ? 'w-full items-center' : ''}`}
      >
        <div className="flex w-full min-w-0 flex-col gap-[1.5cqh]">
          {track ? (
            <>
              <WidgetLabel color="var(--color-media)">{track.app}</WidgetLabel>
              <div className="truncate text-[clamp(12px,min(11cqh,6.4cqw),34px)] font-medium">
                {track.title}
              </div>
              <div className="truncate text-[clamp(9px,min(7cqh,4cqw),18px)] text-muted">{by}</div>
            </>
          ) : (
            <>
              <WidgetLabel color="var(--color-media)">Now playing</WidgetLabel>
              <div className="truncate text-[clamp(11px,min(9cqh,5cqw),24px)] text-muted">
                Nothing playing
              </div>
            </>
          )}
        </div>
        {track && <Progress track={track} now={data.now} />}
        <Transport playing={track?.playing ?? false} />
      </div>
    </WidgetCard>
  )
}
