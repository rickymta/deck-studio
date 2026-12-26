import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react'
import Button from './Button'

export interface MenuItem {
  label: string
  onSelect: () => void
  danger?: boolean
  /** Why it cannot be chosen; null or missing when it can. */
  disabled?: string | null
}

interface Props {
  /** What the button shows. */
  children: ReactNode
  /** Name of the button and of the menu. */
  label: string
  items: MenuItem[]
}

/** A button with a small menu below it. Closes on a choice, on Esc and on a click elsewhere. */
export default function Menu({ children, label, items }: Props) {
  const [open, setOpen] = useState(false)
  const root = useRef<HTMLDivElement>(null)
  const button = useRef<HTMLButtonElement>(null)
  const list = useRef<HTMLDivElement>(null)

  // Below the button to the left, or to the right where the page would cut it off.
  useLayoutEffect(() => {
    const menu = list.current
    if (!open || !menu) return
    const edge = menu.closest('main')?.getBoundingClientRect().left ?? 0
    if (menu.getBoundingClientRect().left < edge) menu.style.inset = 'auto auto auto 0'
  }, [open])

  const entries = () => [...(list.current?.querySelectorAll<HTMLElement>('[role=menuitem]') ?? [])]
  useEffect(() => {
    if (!open) return
    list.current?.querySelector<HTMLElement>('[role=menuitem]')?.focus()
    const outside = (e: PointerEvent) => {
      if (!root.current?.contains(e.target as Node)) setOpen(false)
    }
    document.addEventListener('pointerdown', outside, true)
    return () => document.removeEventListener('pointerdown', outside, true)
  }, [open])

  const close = () => {
    setOpen(false)
    button.current?.focus()
  }
  return (
    <div
      ref={root}
      className="relative"
      onKeyDown={(e) => {
        if (!open) return
        if (e.key === 'Escape') {
          e.preventDefault()
          e.stopPropagation()
          close()
        } else if (e.key === 'Tab') setOpen(false)
        else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
          e.preventDefault()
          const all = entries()
          const at = all.indexOf(document.activeElement as HTMLElement)
          const next = at + (e.key === 'ArrowDown' ? 1 : -1)
          all[(next + all.length) % all.length]?.focus()
        }
      }}
    >
      <Button
        ref={button}
        aria-label={label}
        aria-haspopup="menu"
        aria-expanded={open}
        onClick={() => setOpen(!open)}
      >
        {children}
      </Button>
      {open && (
        <div
          ref={list}
          role="menu"
          aria-label={label}
          className="absolute right-0 z-20 mt-1 w-max max-w-xs min-w-40 rounded-lg border border-line bg-card p-1 shadow-xl shadow-black/50"
        >
          {items.map((item) => (
            <button
              key={item.label}
              type="button"
              role="menuitem"
              aria-disabled={item.disabled ? true : undefined}
              onClick={() => {
                if (item.disabled) return
                close()
                item.onSelect()
              }}
              className={`block w-full rounded-md px-3 py-1.5 text-left text-sm focus-visible:bg-white/10 ${
                item.disabled ? 'text-muted' : 'hover:bg-white/5'
              } ${item.danger && !item.disabled ? 'text-danger' : ''}`}
            >
              {item.label}
              {item.disabled && <span className="block text-xs">{item.disabled}</span>}
            </button>
          ))}
        </div>
      )}
    </div>
  )
}
