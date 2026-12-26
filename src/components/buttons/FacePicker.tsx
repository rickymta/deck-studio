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
import Button from '../ui/Button'
import { inputClass } from '../ui/Field'

const KINDS = ['none', 'image', 'glyph', 'builtin'] as const
const LABELS = { none: 'None', image: 'Image', glyph: 'Text', builtin: 'Icons' }

function BuiltinTile({
  icon,
  selected,
  onPick,
  prefix,
}: {
  prefix: string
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
      aria-label={`${prefix}${icon.name}`}
      aria-pressed={selected}
      onClick={onPick}
      className={`flex h-10 w-10 items-center justify-center rounded bg-bg ${selected ? 'ring-2 ring-accent' : 'hover:bg-white/10'}`}
    >
      {src ? <img src={src} alt="" width={28} height={28} draggable={false} /> : null}
    </button>
  )
}

const DEFAULT_LEGEND = 'Icon'

export default function FacePicker({
  face,
  onChange,
  legend = DEFAULT_LEGEND,
}: {
  face: Face
  onChange: (f: Face) => void
  legend?: string
}) {
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const [icons, setIcons] = useState<BuiltinIcon[]>([])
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

  const prefix = legend === DEFAULT_LEGEND ? '' : `${legend}: `
  return (
    <fieldset>
      <legend className="text-xs uppercase tracking-wide text-muted">{legend}</legend>
      <div role="radiogroup" aria-label={`${legend} type`} className="mt-1 flex gap-1">
        {KINDS.map((k) => (
          <button
            key={k}
            type="button"
            role="radio"
            aria-checked={face.kind === k}
            aria-label={`${prefix}${LABELS[k]}`}
            onClick={() => switchKind(k)}
            className={`rounded-lg px-2 py-1 text-sm ${face.kind === k ? 'bg-white/10 text-text' : 'text-muted hover:bg-white/5 hover:text-text'}`}
          >
            {LABELS[k]}
          </button>
        ))}
      </div>
      {face.kind === 'image' && (
        <div className="mt-2 flex items-center gap-3 rounded-lg border border-dashed border-line p-2">
          <div className="flex h-12 w-12 items-center justify-center rounded bg-bg">
            {face.hash && <FaceThumb face={face} size={40} />}
          </div>
          <div className="text-sm">
            <Button
              aria-label={`${prefix}${busy ? 'Importing…' : 'Choose image…'}`}
              disabled={busy}
              onClick={() => void choose()}
            >
              {busy ? 'Importing…' : 'Choose image…'}
            </Button>
            <p className="mt-1 text-xs text-muted">png, jpg, webp or gif</p>
          </div>
        </div>
      )}
      {face.kind === 'glyph' && (
        <input
          aria-label={`${prefix}Text to show`}
          value={face.text}
          maxLength={16}
          placeholder="1–4 characters or an emoji"
          onChange={(e) => onChange({ kind: 'glyph', text: e.target.value })}
          className={`mt-2 w-full ${inputClass}`}
        />
      )}
      {face.kind === 'builtin' && (
        <div className="mt-2 flex max-h-40 flex-wrap gap-1 overflow-y-auto">
          {icons.map((i) => (
            <BuiltinTile
              key={i.name}
              prefix={prefix}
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
