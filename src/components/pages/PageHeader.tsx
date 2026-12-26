import { useState } from 'react'
import { MAX_NAME, MAX_PAGES, PAGE_ICONS } from '../../lib/pagesEdit'
import type { PanelPage } from '../../lib/panel'
import Alert from '../Alert'
import Button from '../ui/Button'
import Card from '../ui/Card'
import { inputClass } from '../ui/Field'
import Toggle from '../ui/Toggle'
import PageIcon from './PageIcon'

interface Props {
  page: PanelPage
  /** Place in the list of all pages. */
  index: number
  count: number
  notice: string | null
  onChange: (patch: Partial<Pick<PanelPage, 'name' | 'icon'>>) => void
  onShown: (shown: boolean) => void
  onMove: (to: number) => void
  onReplace: () => void
  onDuplicate: () => void
  onClear: () => void
  onDelete: () => void
  /** Opens the button editor; null when the page has no button grid. */
  onEditButtons: (() => void) | null
}

function IconPicker({ icon, onPick }: { icon: string; onPick: (icon: string) => void }) {
  const [open, setOpen] = useState(false)
  return (
    <div
      className="relative"
      onKeyDown={(e) => {
        if (e.key === 'Escape') setOpen(false)
      }}
    >
      <button
        type="button"
        aria-label="Page icon"
        aria-haspopup="dialog"
        aria-expanded={open}
        onClick={() => setOpen(!open)}
        className="grid h-9 w-9 place-items-center rounded-lg border border-line text-accent hover:bg-white/5"
      >
        <PageIcon name={icon} />
      </button>
      {open && (
        <>
          <div aria-hidden className="fixed inset-0 z-10" onClick={() => setOpen(false)} />
          <div
            role="dialog"
            aria-label="Choose an icon"
            className="absolute left-0 top-full z-20 mt-2 grid w-max grid-cols-4 gap-1 rounded-card border border-line bg-card p-2 shadow-xl shadow-black/50"
          >
            {PAGE_ICONS.map((name) => (
              <button
                key={name}
                type="button"
                aria-label={name}
                title={name}
                aria-pressed={name === icon}
                onClick={() => {
                  onPick(name)
                  setOpen(false)
                }}
                className={`grid h-9 w-9 place-items-center rounded-lg hover:bg-white/5 ${name === icon ? 'bg-accent/10 text-accent' : 'text-muted'}`}
              >
                <PageIcon name={name} />
              </button>
            ))}
          </div>
        </>
      )}
    </div>
  )
}

/** Name, icon, visibility and the page-wide actions of the open page. */
export default function PageHeader({
  page,
  index,
  count,
  notice,
  onChange,
  onShown,
  onMove,
  onReplace,
  onDuplicate,
  onClear,
  onDelete,
  onEditButtons,
}: Props) {
  return (
    <Card>
      <div className="flex flex-wrap items-center gap-3">
        <IconPicker icon={page.icon} onPick={(icon) => onChange({ icon })} />
        <input
          aria-label="Page name"
          value={page.name}
          maxLength={MAX_NAME}
          onChange={(e) => onChange({ name: e.target.value })}
          className={`${inputClass} h-9 min-w-40 max-w-80 flex-1`}
        />
        <Toggle label="Show on phone" checked={page.enabled} onChange={onShown} />
        {!page.enabled && <span className="text-xs text-warn">Hidden on the phone</span>}
        <div className="ml-auto flex gap-2">
          <Button
            aria-label="Move page up"
            disabled={index === 0}
            onClick={() => onMove(index - 1)}
          >
            ↑
          </Button>
          <Button
            aria-label="Move page down"
            disabled={index === count - 1}
            onClick={() => onMove(index + 1)}
          >
            ↓
          </Button>
        </div>
      </div>
      <div className="mt-3 flex flex-wrap gap-2">
        {onEditButtons && (
          <Button variant="primary" onClick={onEditButtons}>
            Edit buttons
          </Button>
        )}
        <Button onClick={onReplace}>Replace with template…</Button>
        <Button
          onClick={onDuplicate}
          disabled={count >= MAX_PAGES}
          title={count >= MAX_PAGES ? `At most ${MAX_PAGES} pages` : undefined}
        >
          Duplicate page
        </Button>
        <Button onClick={onClear} disabled={page.widgets.length === 0}>
          Clear
        </Button>
        <Button variant="danger" onClick={onDelete} disabled={count === 1}>
          Delete page
        </Button>
      </div>
      <Alert message={notice} />
    </Card>
  )
}
