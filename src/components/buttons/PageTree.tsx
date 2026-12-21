import { useState } from 'react'
import type { DeckConfig, PageConfig } from '../../lib/deck'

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
          style={{ paddingLeft: depth * 14 }}
          className={`group flex items-center gap-1 rounded px-1 py-0.5 ${p.selected === page.id ? 'bg-zinc-700' : 'hover:bg-zinc-800'} ${over === page.id ? 'ring-1 ring-sky-400' : ''}`}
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
              className="min-w-0 flex-1 rounded border border-zinc-600 bg-zinc-900 px-1 text-sm"
            />
          ) : (
            <button
              type="button"
              onClick={() => p.onSelect(page.id)}
              onDoubleClick={() => setRenaming(page.id)}
              className="min-w-0 flex-1 truncate text-left text-sm"
            >
              {page.parent !== null ? '📁 ' : ''}
              {page.name}
              {isHome && <span className="ml-1 text-xs text-sky-300">(home)</span>}
            </button>
          )}
          <span className="flex gap-0.5 text-xs opacity-0 focus-within:opacity-100 group-hover:opacity-100">
            <button
              type="button"
              title="Rename"
              aria-label={`Rename ${page.name}`}
              onClick={() => setRenaming(page.id)}
              className="rounded px-1 hover:bg-zinc-600"
            >
              ✎
            </button>
            <button
              type="button"
              title="Add folder inside"
              aria-label={`Add folder in ${page.name}`}
              onClick={() => p.onAdd(page.id)}
              className="rounded px-1 hover:bg-zinc-600"
            >
              +
            </button>
            {page.parent === null && !isHome && (
              <button
                type="button"
                title="Make home"
                aria-label={`Make ${page.name} home`}
                onClick={() => p.onSetHome(page.id)}
                className="rounded px-1 hover:bg-zinc-600"
              >
                ⌂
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
                  className="rounded bg-red-700 px-1"
                >
                  Delete?
                </button>
              ) : (
                <button
                  type="button"
                  title="Delete"
                  aria-label={`Delete ${page.name}`}
                  onClick={() => setConfirming(page.id)}
                  className="rounded px-1 hover:bg-zinc-600"
                >
                  ✕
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
    <nav aria-label="Pages" className="rounded-lg border border-zinc-800 p-2">
      <div className="mb-2 flex items-center justify-between">
        <h2 className="text-xs uppercase tracking-wide text-zinc-400">Pages</h2>
        <button
          type="button"
          onClick={() => p.onAdd(null)}
          className="rounded bg-zinc-700 px-2 py-0.5 text-xs hover:bg-zinc-600"
        >
          + Page
        </button>
      </div>
      <ul>{roots.map((r) => node(r, 0))}</ul>
      {(() => {
        const cur = p.deck.pages.find((x) => x.id === p.selected)
        if (!cur) return null
        return (
          <label className="mt-2 block text-xs text-zinc-400">
            Parent of {cur.name}
            <select
              aria-label="Parent"
              value={cur.parent ?? ''}
              onChange={(e) => p.onReparent(cur.id, e.target.value === '' ? null : e.target.value)}
              className="mt-1 w-full rounded border border-zinc-700 bg-zinc-800 px-1 py-0.5 text-sm text-zinc-100"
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
        className={`mt-2 rounded border border-dashed px-2 py-1 text-center text-xs text-zinc-500 ${over === 'root' ? 'border-sky-400' : 'border-zinc-700'}`}
      >
        Drop here to make a top-level page
      </div>
    </nav>
  )
}
