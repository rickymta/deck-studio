import { audioStatus, useLive } from '../../lib/obsApi'

export default function AudioStatus() {
  const a = useLive(audioStatus, 'audio-status')
  if (!a) return null
  return (
    <div
      role="status"
      aria-label="System audio"
      className="flex flex-wrap items-center gap-x-4 gap-y-1 text-sm text-text"
    >
      {a.available ? (
        <>
          <span>Volume: {a.volume}%</span>
          <span>Speakers: {a.muted ? 'muted' : 'on'}</span>
        </>
      ) : (
        <span className="text-muted">No speakers</span>
      )}
      {a.micAvailable ? (
        <span>Microphone: {a.micMuted ? 'muted' : 'on'}</span>
      ) : (
        <span className="text-muted">No microphone</span>
      )}
    </div>
  )
}
