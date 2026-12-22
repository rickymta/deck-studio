import {
  changeAction,
  mergeState,
  type ButtonDef,
  type DeckConfig,
  type FocusField,
} from '../../lib/deck'
import ActionForm from './ActionForm'
import FacePicker from './FacePicker'
import StateEditor from './StateEditor'

export default function Inspector({
  button,
  deck,
  slot,
  slotCount,
  reservedSlot0,
  onMoveTo,
  onChange,
  onDelete,
  focusField,
  onAllowCommand,
  saved,
  busy = false,
}: {
  focusField?: FocusField | null
  /** Saves if needed, then confirms the command of this button. Rejects with a message. */
  onAllowCommand: (buttonId: string) => Promise<void>
  /** The selected button is in the last saved deck. */
  saved: boolean
  /** A save/confirm is in flight: edits would be lost, so the form is inert. */
  busy?: boolean
  button: ButtonDef | null
  deck: DeckConfig
  slot: number | null
  slotCount: number
  reservedSlot0: boolean
  onMoveTo: (to: number, copy: boolean) => void
  onChange: (
    patch: Partial<ButtonDef> | ((b: ButtonDef) => Partial<ButtonDef>),
    coalesce?: string,
  ) => void
  onDelete: () => void
}) {
  if (!button) {
    return (
      <aside className="rounded-lg border border-zinc-800 p-4 text-sm text-zinc-400">
        Select a button to edit it, or drag a preset onto an empty slot.
      </aside>
    )
  }
  const input = 'w-full rounded border border-zinc-700 bg-zinc-800 px-2 py-1 text-sm'
  return (
    <aside
      aria-label="Button properties"
      aria-busy={busy}
      inert={busy}
      className="space-y-4 rounded-lg border border-zinc-800 p-4"
    >
      <label className="block text-sm">
        <span className="text-xs uppercase tracking-wide text-zinc-400">Label</span>
        <input
          value={button.label}
          onChange={(e) => onChange({ label: e.target.value }, 'label')}
          className={`mt-1 ${input}`}
        />
      </label>
      <div className="flex gap-4 text-sm">
        <label>
          <span className="block text-xs uppercase tracking-wide text-zinc-400">Background</span>
          <input
            type="color"
            aria-label="Background color"
            value={button.bg}
            onChange={(e) => onChange({ bg: e.target.value }, 'bg')}
            className="mt-1 h-8 w-14 cursor-pointer rounded border border-zinc-700 bg-transparent"
          />
        </label>
        <label>
          <span className="block text-xs uppercase tracking-wide text-zinc-400">Text</span>
          <input
            type="color"
            aria-label="Text color"
            value={button.fg}
            onChange={(e) => onChange({ fg: e.target.value }, 'fg')}
            className="mt-1 h-8 w-14 cursor-pointer rounded border border-zinc-700 bg-transparent"
          />
        </label>
      </div>
      <FacePicker face={button.face} onChange={(face) => onChange({ face })} />
      <fieldset>
        <legend className="text-xs uppercase tracking-wide text-zinc-400">Mode</legend>
        <div role="radiogroup" aria-label="Mode" className="mt-1 flex gap-1">
          {(button.mode === 'slider'
            ? (['slider'] as const)
            : button.mode === 'confirm'
              ? (['confirm'] as const)
              : (['tap', 'hold'] as const)
          ).map((m) => (
            <button
              key={m}
              type="button"
              role="radio"
              aria-checked={button.mode === m}
              disabled={
                m === 'slider' ||
                m === 'confirm' ||
                (m === 'hold' && button.action.type !== 'hotkey')
              }
              onClick={() => onChange({ mode: m })}
              className={`rounded px-3 py-1 text-sm disabled:opacity-40 ${button.mode === m ? 'bg-zinc-600 text-white' : 'bg-zinc-800 text-zinc-300 hover:bg-zinc-700'}`}
            >
              {m === 'tap' ? 'Tap' : m === 'hold' ? 'Hold' : m === 'confirm' ? 'Confirm' : 'Slider'}
            </button>
          ))}
        </div>
        {button.mode === 'slider' ? (
          <p className="mt-1 text-xs text-zinc-500">The volume action is always a slider.</p>
        ) : button.mode === 'confirm' ? (
          <p className="mt-1 text-xs text-zinc-500">
            Power actions need the button held for 1.5 s on the phone.
          </p>
        ) : (
          button.action.type !== 'hotkey' && (
            <p className="mt-1 text-xs text-zinc-500">Hold is only available for hotkeys.</p>
          )
        )}
      </fieldset>
      <ActionForm
        action={button.action}
        buttonId={button.id}
        saved={saved}
        onAllowCommand={onAllowCommand}
        deck={deck}
        focusField={focusField}
        onPatchAction={(f) => onChange((b) => ({ action: f(b.action) }))}
        onChange={(action, key) => onChange((b) => changeAction(b, action), key)}
      />
      <StateEditor
        button={button}
        onChange={(patch, key) =>
          onChange((b) => ({ state: mergeState(b.state, patch) }), key && `state:${key}`)
        }
      />
      <fieldset>
        <legend className="text-xs uppercase tracking-wide text-zinc-400">Position</legend>
        <div className="mt-1 flex gap-2">
          {(['Move', 'Copy'] as const).map((verb) => (
            <select
              key={verb}
              aria-label={`${verb} to slot`}
              value=""
              onChange={(e) =>
                e.target.value !== '' && onMoveTo(Number(e.target.value), verb === 'Copy')
              }
              className={input}
            >
              <option value="">{verb} to slot…</option>
              {Array.from({ length: slotCount }, (_, i) => i)
                .filter((i) => i !== slot && !(reservedSlot0 && i === 0))
                .map((i) => (
                  <option key={i} value={i}>
                    Slot {i + 1}
                  </option>
                ))}
            </select>
          ))}
        </div>
      </fieldset>
      <button
        type="button"
        onClick={onDelete}
        className="rounded border border-red-700 px-3 py-1 text-sm text-red-300 hover:bg-red-950"
      >
        Delete button
      </button>
    </aside>
  )
}
