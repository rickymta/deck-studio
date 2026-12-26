import type { ReactNode } from 'react'

/** A card that shows only its title until it is opened. */
export default function Disclosure({ title, children }: { title: string; children: ReactNode }) {
  return (
    <details className="group rounded-card border border-line bg-card">
      <summary className="flex cursor-pointer list-none items-center gap-3 rounded-card px-5 py-3 font-semibold [&::-webkit-details-marker]:hidden">
        <span aria-hidden className="text-muted transition-transform group-open:rotate-90">
          ›
        </span>
        {title}
      </summary>
      <div className="px-5 pt-1 pb-5">{children}</div>
    </details>
  )
}
