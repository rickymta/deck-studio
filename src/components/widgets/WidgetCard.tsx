import type { ReactNode } from 'react'

interface Props {
  /** No card: the content sits directly on the page background. */
  bare?: boolean
  className?: string
  children?: ReactNode
}

/** Root of every widget. Sizes inside are in container units, so a widget scales with its cell. */
export default function WidgetCard({ bare = false, className = '', children }: Props) {
  const surface = bare
    ? 'px-[clamp(4px,3cqmin,10px)]'
    : 'rounded-[min(14cqmin,20px)] border border-line bg-card p-[clamp(7px,7cqmin,18px)]'
  return (
    <div className="h-full w-full [container-type:size]">
      <div
        className={`relative flex h-full w-full flex-col overflow-hidden leading-tight ${surface} ${className}`}
      >
        {children}
      </div>
    </div>
  )
}

/** The coloured uppercase label at the top left of a card. */
export function WidgetLabel({ color, children }: { color: string; children: ReactNode }) {
  return (
    <span
      className="min-w-0 shrink-0 truncate text-[clamp(8px,7.2cqmin,13px)] font-bold uppercase tracking-[0.14em]"
      style={{ color }}
    >
      {children}
    </span>
  )
}

/** Muted text in the middle of a widget that has nothing to show. */
export function WidgetEmpty({ children }: { children: ReactNode }) {
  return (
    <div className="flex min-h-0 flex-1 items-center justify-center text-center text-[clamp(9px,7cqmin,15px)] text-muted">
      {children}
    </div>
  )
}
