import { isTauri } from '../../lib/demo'
import type { SectionActions } from '../../lib/dirty'
import Button from '../ui/Button'
import Pill from '../ui/Pill'

export interface ShellInfo {
  /** Phones connected right now. */
  connected: number
}

function Logo() {
  return (
    <svg viewBox="0 0 24 24" width={24} height={24} aria-hidden className="text-accent">
      <g fill="currentColor">
        <rect x="2" y="2" width="9" height="9" rx="2.5" />
        <rect x="13" y="2" width="9" height="9" rx="2.5" opacity="0.55" />
        <rect x="2" y="13" width="9" height="9" rx="2.5" opacity="0.55" />
        <rect x="13" y="13" width="9" height="9" rx="2.5" opacity="0.3" />
      </g>
    </svg>
  )
}

export default function TopBar({
  info,
  actions,
  onPhones,
}: {
  info: ShellInfo
  actions: SectionActions | null
  /** Shows the phones. */
  onPhones: () => void
}) {
  const idle = !actions?.dirty || actions.saving
  return (
    <header className="flex h-14 shrink-0 items-center gap-3 border-b border-line px-5">
      <Logo />
      <span className="font-semibold">DeckStudio</span>
      <button
        type="button"
        onClick={onPhones}
        title="Show phones"
        className="rounded-full hover:brightness-125"
      >
        <span role="status">
          <Pill dot={info.connected > 0}>
            {info.connected} {info.connected === 1 ? 'phone' : 'phones'} connected
          </Pill>
        </span>
      </button>
      {!isTauri && <Pill>Demo data</Pill>}
      <div className="ml-auto flex items-center gap-2">
        {actions?.dirty && (
          <span role="status" className="mr-2 hidden text-sm text-warn min-[1100px]:block">
            Not on the phone until you save
          </span>
        )}
        {actions?.undo !== undefined && (
          <Button onClick={actions.undo ?? undefined} disabled={!actions.undo} title="Ctrl+Z">
            Undo
          </Button>
        )}
        {actions?.redo !== undefined && (
          <Button onClick={actions.redo ?? undefined} disabled={!actions.redo} title="Ctrl+Y">
            Redo
          </Button>
        )}
        {actions?.revert && (
          <Button onClick={actions.revert} disabled={idle}>
            Revert
          </Button>
        )}
        {actions?.save && (
          <Button variant="primary" onClick={actions.save} disabled={idle} title="Ctrl+S">
            {actions.saving ? 'Saving…' : 'Save'}
          </Button>
        )}
      </div>
    </header>
  )
}
