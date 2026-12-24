import { useState } from 'react'
import { MAX_PAGES } from '../../lib/pagesEdit'
import type { PanelPage } from '../../lib/panel'
import Button from '../ui/Button'
import Card from '../ui/Card'
import PageIcon from './PageIcon'

interface Props {
  pages: PanelPage[]
  selected: string
  onSelect: (id: string) => void
  onReorder: (from: number, to: number) => void
  onNew: () => void
}

/** The panel's pages in phone order; drag a row to move it. */
export default function PageList({ pages, selected, onSelect, onReorder, onNew }: Props) {
  // Indexes of the row being dragged and the row under it.
  const [from, setFrom] = useState<number | null>(null)
  const [over, setOver] = useState<number | null>(null)
  const stop = () => {
    setFrom(null)
    setOver(null)
  }
  const marker = (index: number) => {
    if (from === null || over !== index || from === index) return ''
    return from < index
      ? 'shadow-[0_2px_0_var(--color-accent)]'
      : 'shadow-[0_-2px_0_var(--color-accent)]'
  }

  return (
    <Card title="Your pages" className="h-fit">
      <ol className="space-y-1">
        {pages.map((page, index) => (
          <li
            key={page.id}
            draggable
            onDragStart={(e) => {
              e.dataTransfer.effectAllowed = 'move'
              // Some browsers start no drag without data.
              e.dataTransfer.setData('text/plain', page.name)
              setFrom(index)
            }}
            onDragOver={(e) => {
              if (from === null) return
              e.preventDefault()
              e.dataTransfer.dropEffect = 'move'
              setOver(index)
            }}
            onDrop={(e) => {
              if (from === null) return
              e.preventDefault()
              onReorder(from, index)
              stop()
            }}
            onDragEnd={stop}
            className={`rounded-lg ${marker(index)}`}
          >
            <button
              type="button"
              aria-current={page.id === selected ? 'true' : undefined}
              title={page.enabled ? undefined : 'Hidden on the phone'}
              onClick={() => onSelect(page.id)}
              className={`flex w-full items-center gap-2.5 rounded-lg border px-2.5 py-2 text-left text-sm ${
                page.id === selected
                  ? 'border-accent/40 bg-accent/10 text-text'
                  : 'border-transparent text-muted hover:bg-white/5 hover:text-text'
              }`}
            >
              <span className="w-4 shrink-0 text-right text-xs tabular-nums text-muted">
                {index + 1}
              </span>
              <span
                className={`flex min-w-0 flex-1 items-center gap-2.5 ${page.enabled ? '' : 'opacity-50'}`}
              >
                <PageIcon name={page.icon} size={16} />
                <span className="min-w-0 flex-1 truncate">{page.name}</span>
              </span>
              <span
                aria-label={`${page.widgets.length} widgets`}
                className="shrink-0 rounded-full bg-white/5 px-2 text-xs tabular-nums text-muted"
              >
                {page.widgets.length}
              </span>
            </button>
          </li>
        ))}
      </ol>
      <Button
        onClick={onNew}
        disabled={pages.length >= MAX_PAGES}
        title={pages.length >= MAX_PAGES ? `At most ${MAX_PAGES} pages` : undefined}
        className="mt-3 w-full"
      >
        New page
      </Button>
    </Card>
  )
}
