import { getCurrentWebview } from '@tauri-apps/api/webview'
import { useEffect, useRef, useState } from 'react'
import type { Face } from '../../lib/deck'
import {
  IMAGE_FILTER,
  builtinIcons,
  importIcon,
  iconDataUrl,
  pickFile,
  type BuiltinIcon,
} from '../../lib/deckApi'
import Alert from '../Alert'
import FaceThumb from './FaceThumb'

const KINDS = ['none', 'image', 'glyph', 'builtin'] as const
const LABELS = { none: 'None', image: 'Image', glyph: 'Glyph', builtin: 'Built-in' }
const IMAGE_EXT = /\.(png|jpe?g|webp|gif)$/i

function BuiltinTile({
  icon,
  selected,
  onPick,
}: {
  icon: BuiltinIcon
  selected: boolean
  onPick: () => void
}) {
  const [src, setSrc] = useState<string | null>(null)
  useEffect(() => {
    let active = true
    iconDataUrl(icon.hash)
      .then((s) => {
        if (active) setSrc(s)
      })
      .catch(() => undefined)
    return () => {
      active = false
    }
  }, [icon.hash])
  return (
    <button
      type="button"
      title={icon.name}
      aria-label={icon.name}
      aria-pressed={selected}
      onClick={onPick}
      className={`flex h-10 w-10 items-center justify-center rounded bg-zinc-800 ${selected ? 'ring-2 ring-sky-400' : 'hover:bg-zinc-700'}`}
    >
      {src ? <img src={src} alt="" width={28} height={28} draggable={false} /> : null}
    </button>
  )
}

export default function FacePicker({
  face,
  onChange,
}: {
  face: Face
  onChange: (f: Face) => void
}) {
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const [icons, setIcons] = useState<BuiltinIcon[]>([])
  const zone = useRef<HTMLDivElement>(null)
  const onChangeRef = useRef(onChange)
  useEffect(() => {
    onChangeRef.current = onChange
  })

  useEffect(() => {
    if (face.kind !== 'builtin') return
    let active = true
    builtinIcons()
      .then((l) => {
        if (active) setIcons(l)
      })
      .catch((e: unknown) => {
        if (active) setError(String(e))
      })
    return () => {
      active = false
    }
  }, [face.kind])

  const importPath = async (path: string) => {
    setBusy(true)
    setError(null)
    try {
      const hash = await importIcon(path)
      onChangeRef.current({ kind: 'image', hash })
    } catch (e) {
      setError(String(e))
    } finally {
      setBusy(false)
    }
  }
  const importRef = useRef(importPath)
  useEffect(() => {
    importRef.current = importPath
  })

  // Dropping an image file from the OS onto the zone (Tauri delivers paths, not HTML5 files).
  useEffect(() => {
    if (face.kind !== 'image') return
    let active = true
    let unlisten: (() => void) | undefined
    try {
      getCurrentWebview()
        .onDragDropEvent((event) => {
          if (event.payload.type !== 'drop') return
          const rect = zone.current?.getBoundingClientRect()
          const { x, y } = event.payload.position
          const ratio = window.devicePixelRatio || 1
          if (
            !rect ||
            x / ratio < rect.left ||
            x / ratio > rect.right ||
            y / ratio < rect.top ||
            y / ratio > rect.bottom
          ) {
            return
          }
          const path = event.payload.paths.find((p) => IMAGE_EXT.test(p))
          if (path) void importRef.current(path)
          else setError('Drop a png, jpg, webp or gif image')
        })
        .then((fn) => {
          if (active) unlisten = fn
          else fn()
        })
        .catch(() => undefined)
    } catch {
      // Not running inside Tauri (plain browser): drag-and-drop of files is unavailable.
    }
    return () => {
      active = false
      unlisten?.()
    }
  }, [face.kind])

  const choose = async () => {
    setError(null)
    try {
      const path = await pickFile(IMAGE_FILTER)
      if (path) await importPath(path)
    } catch (e) {
      setError(String(e))
    }
  }

  const switchKind = (kind: Face['kind']) => {
    if (kind === face.kind) return
    if (kind === 'none') onChange({ kind: 'none' })
    else if (kind === 'image') onChange({ kind: 'image', hash: '' })
    else if (kind === 'glyph') onChange({ kind: 'glyph', text: '' })
    else onChange({ kind: 'builtin', name: '' })
    setError(null)
  }

  return (
    <fieldset>
      <legend className="text-xs uppercase tracking-wide text-zinc-400">Face</legend>
      <div role="radiogroup" aria-label="Face type" className="mt-1 flex gap-1">
        {KINDS.map((k) => (
          <button
            key={k}
            type="button"
            role="radio"
            aria-checked={face.kind === k}
            onClick={() => switchKind(k)}
            className={`rounded px-2 py-1 text-sm ${face.kind === k ? 'bg-zinc-600 text-white' : 'bg-zinc-800 text-zinc-300 hover:bg-zinc-700'}`}
          >
            {LABELS[k]}
          </button>
        ))}
      </div>
      {face.kind === 'image' && (
        <div
          ref={zone}
          className="mt-2 flex items-center gap-3 rounded border border-dashed border-zinc-600 p-2"
        >
          <div className="flex h-12 w-12 items-center justify-center rounded bg-zinc-800">
            {face.hash && <FaceThumb face={face} size={40} />}
          </div>
          <div className="text-sm">
            <button
              type="button"
              disabled={busy}
              onClick={() => void choose()}
              className="rounded bg-zinc-700 px-3 py-1 hover:bg-zinc-600 disabled:opacity-50"
            >
              {busy ? 'Importing…' : 'Choose image…'}
            </button>
            <p className="mt-1 text-xs text-zinc-500">or drop a png/jpg/webp/gif here</p>
          </div>
        </div>
      )}
      {face.kind === 'glyph' && (
        <input
          aria-label="Glyph text"
          value={face.text}
          maxLength={16}
          placeholder="1–4 characters or an emoji"
          onChange={(e) => onChange({ kind: 'glyph', text: e.target.value })}
          className="mt-2 w-full rounded border border-zinc-700 bg-zinc-800 px-2 py-1"
        />
      )}
      {face.kind === 'builtin' && (
        <div className="mt-2 flex max-h-40 flex-wrap gap-1 overflow-y-auto">
          {icons.map((i) => (
            <BuiltinTile
              key={i.name}
              icon={i}
              selected={face.name === i.name}
              onPick={() => onChange({ kind: 'builtin', name: i.name })}
            />
          ))}
        </div>
      )}
      <Alert message={error} />
    </fieldset>
  )
}
