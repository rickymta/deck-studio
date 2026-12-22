import { useState } from 'react'
import {
  MEETING_FILTERS,
  filterPresets,
  type MeetingFilter,
  type Preset,
  type PresetGroup,
} from '../../lib/deck'
import FaceThumb from './FaceThumb'
import { PRESET_MIME } from './GridEditor'

const GROUPS: { group: PresetGroup; label: string }[] = [
  { group: 'office', label: 'Office' },
  { group: 'stream', label: 'Stream' },
  { group: 'system', label: 'System' },
  { group: 'meeting', label: 'Meeting' },
  { group: 'window', label: 'Window' },
  { group: 'dev', label: 'Dev' },
]

export default function PresetLibrary({
  presets,
  onPlace,
}: {
  presets: Preset[]
  onPlace: (preset: Preset) => void
}) {
  const [group, setGroup] = useState<PresetGroup>('office')
  const [app, setApp] = useState<MeetingFilter>('all')
  const [q, setQ] = useState('')
  const shown = filterPresets(presets, group, q, app)
  return (
    <section aria-label="Preset library" className="rounded-lg border border-zinc-800 p-3">
      <div className="flex items-center gap-3">
        <div role="tablist" className="flex gap-1">
          {GROUPS.map(({ group: g, label }) => (
            <button
              key={g}
              type="button"
              role="tab"
              aria-selected={group === g}
              onClick={() => setGroup(g)}
              className={`rounded px-3 py-1 text-sm ${group === g ? 'bg-zinc-600 text-white' : 'bg-zinc-800 text-zinc-300 hover:bg-zinc-700'}`}
            >
              {label}
            </button>
          ))}
        </div>
        {group === 'meeting' && (
          <select
            aria-label="Meeting app"
            value={app}
            onChange={(e) => setApp(e.target.value as MeetingFilter)}
            className="rounded border border-zinc-700 bg-zinc-800 px-2 py-1 text-sm"
          >
            {MEETING_FILTERS.map((f) => (
              <option key={f.value} value={f.value}>
                {f.label}
              </option>
            ))}
          </select>
        )}
        <input
          type="search"
          aria-label="Search presets"
          placeholder="Search presets"
          value={q}
          onChange={(e) => setQ(e.target.value)}
          className="w-56 rounded border border-zinc-700 bg-zinc-800 px-2 py-1 text-sm"
        />
        <span className="text-xs text-zinc-500">
          Drag onto a slot, or click to place in the selected / first empty slot.
        </span>
      </div>
      <ul className="mt-3 flex flex-wrap gap-2">
        {shown.map((p) => (
          <li key={p.id}>
            <button
              type="button"
              draggable
              onDragStart={(e) => {
                e.dataTransfer.setData(PRESET_MIME, p.id)
                e.dataTransfer.effectAllowed = 'copy'
              }}
              onClick={() => onPlace(p)}
              style={{ backgroundColor: p.bg }}
              className="flex h-20 w-24 flex-col items-center justify-center gap-1 rounded-lg p-1 text-xs text-[#E8ECF4] hover:brightness-125"
            >
              <FaceThumb face={p.face} size={32} />
              <span className="max-w-full truncate">{p.name}</span>
            </button>
          </li>
        ))}
        {shown.length === 0 && <li className="text-sm text-zinc-500">No presets match.</li>}
      </ul>
    </section>
  )
}
