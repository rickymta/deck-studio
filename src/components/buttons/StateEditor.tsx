import {
  buildStateSource,
  stateSourceKind,
  type ButtonDef,
  type StateDef,
  type StateSourceKind,
} from '../../lib/deck'
import FacePicker from './FacePicker'
import FaceThumb from './FaceThumb'

const SOURCES: { kind: StateSourceKind; label: string }[] = [
  { kind: 'auto', label: 'Automatic (from the action)' },
  { kind: 'recording', label: 'OBS is recording' },
  { kind: 'streaming', label: 'OBS is streaming' },
  { kind: 'sourceMuted', label: 'OBS source is muted…' },
  { kind: 'scene', label: 'OBS scene is current…' },
]
const input = 'w-full rounded border border-zinc-700 bg-zinc-800 px-2 py-1 text-sm'

function Tile({
  label,
  face,
  bg,
  fg,
  caption,
}: {
  label: string
  face: ButtonDef['face']
  bg: string
  fg: string
  caption: string
}) {
  return (
    <figure className="m-0 text-center">
      <div
        style={{ backgroundColor: bg, color: fg }}
        className="flex h-16 w-20 flex-col items-center justify-center gap-1 rounded-lg text-xs"
      >
        <FaceThumb face={face} size={24} />
        <span className="max-w-full truncate px-1">{label}</span>
      </div>
      <figcaption className="mt-1 text-xs text-zinc-500">{caption}</figcaption>
    </figure>
  )
}

export default function StateEditor({
  button,
  onChange,
}: {
  button: ButtonDef
  onChange: (patch: Partial<StateDef>, coalesce?: string) => void
}) {
  const st: StateDef = button.state ?? {}
  const slider = button.mode === 'slider'
  const system = button.action.type === 'system'
  const live =
    button.action.type === 'monitor' ||
    button.action.type === 'timer' ||
    button.action.type === 'command'
  const src = stateSourceKind(st.source)
  const set = onChange
  const hasFace = st.onFace != null
  const hasBg = st.onBg != null
  const needsSource =
    src.kind === 'auto' && (button.action.type === 'text' || button.action.type === 'launch')

  return (
    <fieldset>
      <legend className="text-xs uppercase tracking-wide text-zinc-400">State</legend>
      {slider || system || live ? (
        <div className="mt-1 text-xs text-zinc-500">
          <p>
            {slider
              ? 'A volume slider follows the system volume; it has no on/off source.'
              : live
                ? 'This button shows its own live label or running state; a state source would override it.'
                : 'System buttons follow the system audio state; they have no on/off source.'}
          </p>
          {st.source != null && (
            <button
              type="button"
              onClick={() => set({ source: null })}
              className="mt-1 rounded bg-zinc-700 px-3 py-1 text-sm text-zinc-100 hover:bg-zinc-600"
            >
              Remove state source
            </button>
          )}
        </div>
      ) : (
        <div className="mt-1 space-y-2">
          <select
            aria-label="State source"
            value={src.kind}
            onChange={(e) => {
              const kind = e.target.value as StateSourceKind
              set({ source: buildStateSource(kind, kind === src.kind ? src.name : '') })
            }}
            className={input}
          >
            {SOURCES.map((o) => (
              <option key={o.kind} value={o.kind}>
                {o.label}
              </option>
            ))}
            {src.kind === 'other' && <option value="other">Unrecognised: {src.name}</option>}
          </select>
          {(src.kind === 'sourceMuted' || src.kind === 'scene') && (
            <input
              aria-label={src.kind === 'scene' ? 'Scene name' : 'Source name'}
              value={src.name}
              placeholder={src.kind === 'scene' ? 'OBS scene name' : 'OBS source name'}
              onChange={(e) =>
                set({ source: buildStateSource(src.kind, e.target.value) }, 'source')
              }
              className={input}
            />
          )}
          {(src.kind === 'sourceMuted' || src.kind === 'scene') && src.name === '' && (
            <p role="status" className="text-xs text-amber-300">
              Enter a name
            </p>
          )}
          {needsSource && (
            <p className="text-xs text-zinc-500">
              This action has no automatic state. Pick a source to make the button light up.
            </p>
          )}
        </div>
      )}

      <div className="mt-3 space-y-2">
        <label className="flex items-center gap-2 text-sm">
          <input
            type="checkbox"
            checked={hasFace}
            onChange={(e) => set({ onFace: e.target.checked ? { kind: 'none' } : null })}
          />
          Different face when on
        </label>
        {st.onFace && (
          <FacePicker legend="On face" face={st.onFace} onChange={(onFace) => set({ onFace })} />
        )}

        <div className="flex items-center gap-2 text-sm">
          <label className="flex items-center gap-2">
            <input
              type="checkbox"
              checked={hasBg}
              onChange={(e) => set({ onBg: e.target.checked ? button.bg : null })}
            />
            Different color when on
          </label>
          {hasBg && (
            <input
              type="color"
              aria-label="On color"
              value={st.onBg ?? button.bg}
              onChange={(e) => set({ onBg: e.target.value }, 'onBg')}
              className="h-8 w-14 cursor-pointer rounded border border-zinc-700 bg-transparent"
            />
          )}
        </div>

        <label className="block text-sm">
          <span className="text-xs uppercase tracking-wide text-zinc-400">Label when on</span>
          <input
            value={st.onLabel ?? ''}
            placeholder={button.label}
            onChange={(e) => set({ onLabel: e.target.value }, 'onLabel')}
            className={`mt-1 ${input}`}
          />
        </label>
      </div>

      <div className="mt-3 flex gap-3" aria-label="State preview">
        <Tile caption="Off" label={button.label} face={button.face} bg={button.bg} fg={button.fg} />
        <Tile
          caption="On"
          label={st.onLabel || button.label}
          face={st.onFace ?? button.face}
          bg={st.onBg ?? button.bg}
          fg={button.fg}
        />
      </div>
    </fieldset>
  )
}
