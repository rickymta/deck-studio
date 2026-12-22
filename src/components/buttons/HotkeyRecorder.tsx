import { useEffect, useRef, useState } from 'react'
import { checkChord, chordFromKeyEvent } from '../../lib/deck'

export default function HotkeyRecorder({
  value,
  onChange,
}: {
  value: string
  onChange: (chord: string) => void
}) {
  const [recording, setRecording] = useState(false)

  const box = useRef<HTMLDivElement>(null)
  const [note, setNote] = useState<string | null>(null)

  useEffect(() => {
    if (!recording) return
    const stop = () => {
      setRecording(false)
      setNote(null)
    }
    const onKey = (e: KeyboardEvent) => {
      // The Buttons tab was hidden while recording: stop and leave the key alone.
      if (!box.current || box.current.offsetParent === null) {
        stop()
        return
      }
      e.preventDefault()
      e.stopPropagation()
      if (e.key === 'Escape' && !(e.ctrlKey || e.altKey || e.shiftKey || e.metaKey)) {
        stop()
        return
      }
      const chord = chordFromKeyEvent(e)
      if (!chord) return
      const bad = checkChord(chord)
      if (bad) {
        setNote(`That key cannot be recorded (${chord}). Type it in the box instead.`)
        return
      }
      setNote(null)
      onChange(chord)
      stop()
    }
    window.addEventListener('keydown', onKey, true)
    window.addEventListener('blur', stop)
    return () => {
      window.removeEventListener('keydown', onKey, true)
      window.removeEventListener('blur', stop)
    }
  }, [recording, onChange])

  return (
    <div ref={box}>
      <div className="flex gap-2">
        <input
          aria-label="Hotkey"
          data-field="hotkey"
          value={value}
          placeholder="ctrl+shift+m"
          onChange={(e) => onChange(e.target.value)}
          className="min-w-0 flex-1 rounded border border-zinc-700 bg-zinc-800 px-2 py-1 font-mono text-sm"
        />
        <button
          type="button"
          onClick={() => {
            setNote(null)
            setRecording((r) => !r)
          }}
          className={`rounded px-3 py-1 text-sm ${recording ? 'bg-red-700 text-white' : 'bg-zinc-700 hover:bg-zinc-600'}`}
        >
          {recording ? 'Cancel' : 'Record'}
        </button>
      </div>
      {recording ? (
        <p role="status" className="mt-1 text-xs text-amber-300">
          Press the key combination now… (Esc cancels)
        </p>
      ) : (
        <p className="mt-1 text-xs text-zinc-500">
          System shortcuts the OS intercepts cannot be recorded — type them above instead.
        </p>
      )}
      {note && (
        <p role="alert" className="mt-1 text-xs text-red-300">
          {note}
        </p>
      )}
    </div>
  )
}
