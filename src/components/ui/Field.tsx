import type { ReactNode } from 'react'

/** Look of every text-like control; add the width where it is used. */
export const inputClass =
  'rounded-lg border border-line bg-bg px-2.5 py-1.5 text-sm text-text placeholder:text-muted/70 disabled:opacity-40'

/** A control with its label above it. */
export default function Field({ label, children }: { label: string; children: ReactNode }) {
  return (
    <label className="block text-sm">
      <span className="mb-1 block text-xs uppercase tracking-wide text-muted">{label}</span>
      {children}
    </label>
  )
}
