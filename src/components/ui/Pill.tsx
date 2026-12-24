import type { ReactNode } from 'react'

interface Props {
  /** Shows a status dot: lit (`true`) or grey (`false`). */
  dot?: boolean
  children: ReactNode
}

export default function Pill({ dot, children }: Props) {
  return (
    <span className="inline-flex items-center gap-2 whitespace-nowrap rounded-full border border-line bg-card px-3 py-1 text-xs text-muted">
      {dot !== undefined && (
        <span
          aria-hidden
          className={`h-2 w-2 rounded-full ${dot ? 'bg-green-500' : 'bg-muted/50'}`}
        />
      )}
      {children}
    </span>
  )
}
