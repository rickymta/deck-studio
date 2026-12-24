import { useEffect, useRef, useState } from 'react'
import { checkChord, chordFromKeyEvent } from '../../lib/deck'
import Button from '../ui/Button'
import { inputClass } from '../ui/Field'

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
          className={`min-w-0 flex-1 font-mono ${inputClass}`}
        />
        <Button
          onClick={() => {
            setNote(null)
            setRecording((r) => !r)
          }}
          variant={recording ? 'danger' : 'outline'}
        >
          {recording ? 'Cancel' : 'Record'}
        </Button>
      </div>
      {recording ? (
        <p role="status" className="mt-1 text-xs text-warn">
          Press the key combination now… (Esc cancels)
        </p>
      ) : (
        <p className="mt-1 text-xs text-muted">
          System shortcuts the OS intercepts cannot be recorded — type them above instead.
        </p>
      )}
      {note && (
        <p role="alert" className="mt-1 text-xs text-danger">
          {note}
        </p>
      )}
    </div>
  )
}
