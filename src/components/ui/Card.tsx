import type { ReactNode } from 'react'

interface Props {
  title?: string
  description?: string
  className?: string
  children: ReactNode
}

export default function Card({ title, description, className = '', children }: Props) {
  return (
    <section
      aria-label={title}
      className={`rounded-card border border-line bg-card p-5 ${className}`}
    >
      {title && (
        <header className="mb-3">
          <h2 className="font-semibold">{title}</h2>
          {description && <p className="mt-0.5 text-sm text-muted">{description}</p>}
        </header>
      )}
      {children}
    </section>
  )
}
