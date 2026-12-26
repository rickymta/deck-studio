import {
  changeAction,
  mergeState,
  type ButtonDef,
  type DeckConfig,
  type FocusField,
} from '../../lib/deck'
import { buttonOff, type OffPlugins } from '../../lib/plugins'
import OffNote from '../OffNote'
import ActionForm from './ActionForm'
import FacePicker from './FacePicker'
import StateEditor from './StateEditor'
import Button from '../ui/Button'
import Card from '../ui/Card'
import { inputClass } from '../ui/Field'
import Icon from '../ui/Icon'

export default function Inspector({
  button,
  deck,
  off,
  slot,
  slotCount,
  reservedSlot0,
  onMoveTo,
  onChange,
  onDelete,
  onClose,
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
  button: ButtonDef
  deck: DeckConfig
  off: OffPlugins
  slot: number
  slotCount: number
  reservedSlot0: boolean
  onMoveTo: (to: number, copy: boolean) => void
  onChange: (
    patch: Partial<ButtonDef> | ((b: ButtonDef) => Partial<ButtonDef>),
    coalesce?: string,
  ) => void
  onDelete: () => void
  onClose: () => void
}) {
  const input = `w-full ${inputClass}`
  const missing = buttonOff(button.action, off)
  return (
    <div aria-busy={busy} inert={busy}>
      <Card
        title="Button"
        action={
          <Button size="xs" aria-label="Close" title="Close" onClick={onClose}>
            <Icon name="close" />
          </Button>
        }
      >
        <div className="space-y-4">
          {missing && <OffNote what="button" plugin={missing} />}
          <label className="block text-sm">
            <span className="text-xs uppercase tracking-wide text-muted">Label</span>
            <input
              value={button.label}
              onChange={(e) => onChange({ label: e.target.value }, 'label')}
              className={`mt-1 ${input}`}
            />
          </label>
          <div className="flex gap-4 text-sm">
            <label>
              <span className="block text-xs uppercase tracking-wide text-muted">Background</span>
              <input
                type="color"
                aria-label="Background color"
                value={button.bg}
                onChange={(e) => onChange({ bg: e.target.value }, 'bg')}
                className="mt-1 h-8 w-14 cursor-pointer rounded border border-line bg-transparent"
              />
            </label>
            <label>
              <span className="block text-xs uppercase tracking-wide text-muted">Text color</span>
              <input
                type="color"
                aria-label="Text color"
                value={button.fg}
                onChange={(e) => onChange({ fg: e.target.value }, 'fg')}
                className="mt-1 h-8 w-14 cursor-pointer rounded border border-line bg-transparent"
              />
            </label>
          </div>
          <FacePicker face={button.face} onChange={(face) => onChange({ face })} />
          <fieldset>
            <legend className="text-xs uppercase tracking-wide text-muted">Press</legend>
            <div role="radiogroup" aria-label="Press" className="mt-1 flex gap-1">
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
                  className={`rounded-lg px-3 py-1 text-sm disabled:opacity-40 ${button.mode === m ? 'bg-white/10 text-text' : 'text-muted hover:bg-white/5 hover:text-text'}`}
                >
                  {m === 'tap'
                    ? 'Tap'
                    : m === 'hold'
                      ? 'Hold'
                      : m === 'confirm'
                        ? 'Confirm'
                        : 'Slider'}
                </button>
              ))}
            </div>
            {button.mode === 'slider' ? (
              <p className="mt-1 text-xs text-muted">The volume action is always a slider.</p>
            ) : button.mode === 'confirm' ? (
              <p className="mt-1 text-xs text-muted">
                Power actions need the button held for 1.5 s on the phone.
              </p>
            ) : (
              button.action.type !== 'hotkey' && (
                <p className="mt-1 text-xs text-muted">Hold is only available for hotkeys.</p>
              )
            )}
          </fieldset>
          <ActionForm
            action={button.action}
            buttonId={button.id}
            saved={saved}
            onAllowCommand={onAllowCommand}
            deck={deck}
            off={off}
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
            <legend className="text-xs uppercase tracking-wide text-muted">Position</legend>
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
          <Button onClick={onDelete} variant="danger">
            Delete button
          </Button>
        </div>
      </Card>
    </div>
  )
}
