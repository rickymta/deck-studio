import { useEffect, useRef, useState } from 'react'
import { MAX_PAGES } from '../../lib/pagesEdit'
import type { PanelPage } from '../../lib/panel'
import PageIcon from '../pages/PageIcon'
import Button from '../ui/Button'
import Icon from '../ui/Icon'
import Menu, { type MenuItem } from '../ui/Menu'

interface Props {
  pages: PanelPage[]
  /** Null while a button set is open that no page shows. */
  selected: PanelPage | null
  /** What can be done with the open page. */
  menu: MenuItem[]
  onSelect: (id: string) => void
  onReorder: (from: number, to: number) => void
  onNew: () => void
  onSets: () => void
}

/** The pages in phone order; drag one to move it. */
export default function PageTabs({
  pages,
  selected,
  menu,
  onSelect,
  onReorder,
  onNew,
  onSets,
}: Props) {
  // Indexes of the page being dragged and the one under it.
  const [from, setFrom] = useState<number | null>(null)
  const [over, setOver] = useState<number | null>(null)
  const open = useRef<HTMLLIElement>(null)
  useEffect(() => {
    open.current?.scrollIntoView({ block: 'nearest', inline: 'nearest' })
  }, [selected?.id])

  const stop = () => {
    setFrom(null)
    setOver(null)
  }
  const marker = (index: number) => {
    if (from === null || over !== index || from === index) return ''
    return from < index
      ? 'shadow-[2px_0_0_var(--color-accent)]'
      : 'shadow-[-2px_0_0_var(--color-accent)]'
  }
  const full = pages.length >= MAX_PAGES

  return (
    <nav aria-label="Pages" className="flex items-center gap-2">
      <ol className="flex min-w-0 gap-1 overflow-x-auto p-0.5">
        {pages.map((page, index) => (
          <li
            key={page.id}
            ref={page === selected ? open : undefined}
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
            className={`shrink-0 rounded-lg ${marker(index)}`}
          >
            <button
              type="button"
              aria-current={page === selected ? 'page' : undefined}
              title={page.enabled ? undefined : 'Hidden on the phone'}
              onClick={() => onSelect(page.id)}
              className={`flex items-center gap-2 rounded-lg border px-3 py-1.5 text-sm ${
                page === selected
                  ? 'border-accent/40 bg-accent/10 text-text'
                  : 'border-transparent text-muted hover:bg-white/5 hover:text-text'
              }`}
            >
              <span className={`flex items-center gap-2 ${page.enabled ? '' : 'opacity-50'}`}>
                <PageIcon name={page.icon} size={16} />
                <span className="max-w-40 truncate">{page.name}</span>
              </span>
              {!page.enabled && <Icon name="hidden" />}
              {!page.enabled && <span className="sr-only">(hidden on the phone)</span>}
            </button>
          </li>
        ))}
      </ol>
      <Button
        aria-label="New page"
        onClick={onNew}
        disabled={full}
        title={full ? `At most ${MAX_PAGES} pages` : 'New page'}
      >
        +
      </Button>
      {selected && (
        <Menu label={`More for ${selected.name}`} items={menu}>
          ⋯
        </Menu>
      )}
      <Button className="ml-auto shrink-0" onClick={onSets}>
        Button sets
      </Button>
    </nav>
  )
}
