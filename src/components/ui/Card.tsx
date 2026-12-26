import type { ReactNode } from 'react'

interface Props {
  title?: string
  description?: string
  className?: string
  /** At the right of the title. */
  action?: ReactNode
  children: ReactNode
}

export default function Card({ title, description, className = '', action, children }: Props) {
  return (
    <section
      aria-label={title}
      className={`rounded-card border border-line bg-card p-5 ${className}`}
    >
      {title && (
        <header className="mb-3">
          <div className="flex items-center justify-between gap-2">
            <h2 className="min-w-0 truncate font-semibold">{title}</h2>
            {action}
          </div>
          {description && <p className="mt-0.5 text-sm text-muted">{description}</p>}
        </header>
      )}
      {children}
    </section>
  )
}
