import { useState } from 'react'
import type { DeckConfig, PageConfig } from '../../lib/deck'
import Button from '../ui/Button'
import { inputClass } from '../ui/Field'
import Icon from '../ui/Icon'

const MIME = 'application/x-deck-page'

interface Props {
  deck: DeckConfig
  selected: string
  onSelect: (id: string) => void
  onAdd: (parent: string | null) => void
  onRename: (id: string, name: string) => void
  onDelete: (id: string) => void
  onSetHome: (id: string) => void
  onReparent: (id: string, parent: string | null) => void
}

export default function PageTree(p: Props) {
  const [renaming, setRenaming] = useState<string | null>(null)
  const [confirming, setConfirming] = useState<string | null>(null)
  const [over, setOver] = useState<string | null>(null)

  const dropOn = (target: string | null) => (e: React.DragEvent) => {
    const id = e.dataTransfer.getData(MIME)
    setOver(null)
    if (!id) return
    e.preventDefault()
    e.stopPropagation()
    p.onReparent(id, target)
  }
  const allowDrop = (key: string) => (e: React.DragEvent) => {
    if (e.dataTransfer.types.includes(MIME)) {
      e.preventDefault()
      setOver(key)
    }
  }

  const node = (page: PageConfig, depth: number) => {
    const children = p.deck.pages.filter((c) => c.parent === page.id)
    const isHome = p.deck.home === page.id
    return (
      <li key={page.id}>
        <div
          draggable
          onDragStart={(e) => e.dataTransfer.setData(MIME, page.id)}
          onDragOver={allowDrop(page.id)}
          onDragLeave={() => setOver(null)}
          onDrop={dropOn(page.id)}
          style={{ paddingLeft: 8 + depth * 14 }}
          className={`group flex items-center gap-1 rounded-lg px-2 py-1 ${p.selected === page.id ? 'bg-white/10' : 'hover:bg-white/5'} ${over === page.id ? 'ring-1 ring-accent' : ''}`}
        >
          {renaming === page.id ? (
            <input
              autoFocus
              aria-label="Page name"
              defaultValue={page.name}
              onBlur={(e) => {
                p.onRename(page.id, e.target.value.trim() || page.name)
                setRenaming(null)
              }}
              onKeyDown={(e) => {
                if (e.key === 'Enter') e.currentTarget.blur()
                if (e.key === 'Escape') setRenaming(null)
              }}
              className="min-w-0 flex-1 rounded border border-line bg-bg px-1 text-sm"
            />
          ) : (
            <button
              type="button"
              onClick={() => p.onSelect(page.id)}
              onDoubleClick={() => setRenaming(page.id)}
              className="flex min-w-0 flex-1 items-center gap-1.5 text-left text-sm"
            >
              {page.parent !== null && <Icon name="folder" />}
              <span className="truncate">{page.name}</span>
              {isHome && <span className="text-xs text-accent">(home)</span>}
            </button>
          )}
          <span className="flex gap-0.5 text-xs opacity-0 focus-within:opacity-100 group-hover:opacity-100">
            <button
              type="button"
              title="Rename"
              aria-label={`Rename ${page.name}`}
              onClick={() => setRenaming(page.id)}
              className="rounded px-1 hover:bg-white/10"
            >
              <Icon name="pencil" />
            </button>
            <button
              type="button"
              title="Add folder inside"
              aria-label={`Add folder in ${page.name}`}
              onClick={() => p.onAdd(page.id)}
              className="rounded px-1 hover:bg-white/10"
            >
              <Icon name="plus" />
            </button>
            {page.parent === null && !isHome && (
              <button
                type="button"
                title="Make home"
                aria-label={`Make ${page.name} home`}
                onClick={() => p.onSetHome(page.id)}
                className="rounded px-1 hover:bg-white/10"
              >
                <Icon name="home" />
              </button>
            )}
            {!isHome &&
              (confirming === page.id ? (
                <button
                  type="button"
                  aria-label={`Confirm delete ${page.name}`}
                  onClick={() => {
                    setConfirming(null)
                    p.onDelete(page.id)
                  }}
                  onBlur={() => setConfirming(null)}
                  className="rounded bg-danger px-1 text-bg"
                >
                  Delete?
                </button>
              ) : (
                <button
                  type="button"
                  title="Delete"
                  aria-label={`Delete ${page.name}`}
                  onClick={() => setConfirming(page.id)}
                  className="rounded px-1 hover:bg-white/10"
                >
                  <Icon name="close" />
                </button>
              ))}
          </span>
        </div>
        {children.length > 0 && <ul>{children.map((c) => node(c, depth + 1))}</ul>}
      </li>
    )
  }

  const roots = p.deck.pages.filter((x) => x.parent === null)
  return (
    <nav aria-label="Pages" className="self-start rounded-card border border-line bg-card p-3">
      <div className="mb-2 flex items-center justify-between">
        <h2 className="text-xs uppercase tracking-wide text-muted">Pages</h2>
        <Button onClick={() => p.onAdd(null)} size="xs">
          + Page
        </Button>
      </div>
      <ul>{roots.map((r) => node(r, 0))}</ul>
      {(() => {
        const cur = p.deck.pages.find((x) => x.id === p.selected)
        if (!cur) return null
        return (
          <label className="mt-2 block text-xs text-muted">
            Parent of {cur.name}
            <select
              aria-label="Parent"
              value={cur.parent ?? ''}
              onChange={(e) => p.onReparent(cur.id, e.target.value === '' ? null : e.target.value)}
              className={`mt-1 w-full ${inputClass}`}
            >
              <option value="">(top level)</option>
              {p.deck.pages
                .filter((x) => x.id !== cur.id)
                .map((x) => (
                  <option key={x.id} value={x.id}>
                    {x.name}
                  </option>
                ))}
            </select>
          </label>
        )
      })()}
      <div
        onDragOver={allowDrop('root')}
        onDragLeave={() => setOver(null)}
        onDrop={dropOn(null)}
        className={`mt-2 rounded border border-dashed px-2 py-1 text-center text-xs text-muted ${over === 'root' ? 'border-accent' : 'border-line'}`}
      >
        Drop here to make a top-level page
      </div>
    </nav>
  )
}
