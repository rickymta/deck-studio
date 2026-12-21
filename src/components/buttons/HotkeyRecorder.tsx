import { useEffect, useState } from 'react'
import { chordFromKeyEvent } from '../../lib/deck'

export default function HotkeyRecorder({
  value,
  onChange,
}: {
  value: string
  onChange: (chord: string) => void
}) {
  const [recording, setRecording] = useState(false)

  useEffect(() => {
    if (!recording) return
    const onKey = (e: KeyboardEvent) => {
      e.preventDefault()
      e.stopPropagation()
      const chord = chordFromKeyEvent(e)
      if (chord) {
        onChange(chord)
        setRecording(false)
      }
    }
    window.addEventListener('keydown', onKey, true)
    return () => window.removeEventListener('keydown', onKey, true)
  }, [recording, onChange])

  return (
    <div>
      <div className="flex gap-2">
        <input
          aria-label="Hotkey"
          value={value}
          placeholder="ctrl+shift+m"
          onChange={(e) => onChange(e.target.value)}
          className="min-w-0 flex-1 rounded border border-zinc-700 bg-zinc-800 px-2 py-1 font-mono text-sm"
        />
        <button
          type="button"
          onClick={() => setRecording((r) => !r)}
          className={`rounded px-3 py-1 text-sm ${recording ? 'bg-red-700 text-white' : 'bg-zinc-700 hover:bg-zinc-600'}`}
        >
          {recording ? 'Cancel' : 'Record'}
        </button>
      </div>
      {recording ? (
        <p role="status" className="mt-1 text-xs text-amber-300">
          Press the key combination now…
        </p>
      ) : (
        <p className="mt-1 text-xs text-zinc-500">
          System shortcuts the OS intercepts cannot be recorded — type them above instead.
        </p>
      )}
    </div>
  )
}
