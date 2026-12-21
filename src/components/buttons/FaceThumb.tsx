import { useEffect, useState } from 'react'
import type { Face } from '../../lib/deck'
import { faceHash, iconDataUrl } from '../../lib/deckApi'

/** Renders a button face: picture (image/built-in), glyph text, or nothing. */
export default function FaceThumb({ face, size = 40 }: { face: Face; size?: number }) {
  const [url, setUrl] = useState<{ key: string; src: string | null } | null>(null)
  const key =
    face.kind === 'image' ? `i:${face.hash}` : face.kind === 'builtin' ? `b:${face.name}` : ''
  useEffect(() => {
    if (!key) return
    let active = true
    faceHash(face)
      .then((hash) => (hash ? iconDataUrl(hash) : null))
      .then((src) => {
        if (active) setUrl({ key, src })
      })
      .catch(() => {
        if (active) setUrl({ key, src: null })
      })
    return () => {
      active = false
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps -- `key` captures the face identity
  }, [key])
  if (face.kind === 'glyph') {
    return (
      <span style={{ fontSize: size * 0.7, lineHeight: 1 }} aria-hidden>
        {face.text}
      </span>
    )
  }
  if (!key) return null
  if (url?.key === key && url.src) {
    return <img src={url.src} alt="" width={size} height={size} draggable={false} />
  }
  return (
    <span
      style={{ width: size, height: size }}
      className="inline-block rounded bg-white/10"
      aria-hidden
    />
  )
}
