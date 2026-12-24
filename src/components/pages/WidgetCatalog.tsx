import { useState } from 'react'
import { catalogGroups } from '../../lib/pagesEdit'
import type { WidgetSpec } from '../../lib/panel'
import Alert from '../Alert'
import Card from '../ui/Card'
import { inputClass } from '../ui/Field'

interface Props {
  specs: WidgetSpec[]
  notice: string | null
  onAdd: (spec: WidgetSpec) => void
}

/** Every widget type; a click adds one to the open page. */
export default function WidgetCatalog({ specs, notice, onAdd }: Props) {
  const [query, setQuery] = useState('')
  const groups = catalogGroups(specs, query)
  return (
    <Card title="Add a widget" description="Click one to put it in the first free spot.">
      <input
        type="search"
        aria-label="Search widgets"
        placeholder="Search widgets"
        value={query}
        onChange={(e) => setQuery(e.target.value)}
        className={`${inputClass} w-full`}
      />
      <Alert message={notice} />
      {groups.length === 0 && <p className="mt-4 text-sm text-muted">No widget matches.</p>}
      {groups.map((group) => (
        <section key={group.name} aria-label={group.name} className="mt-4">
          <h3 className="mb-2 text-xs uppercase tracking-wide text-muted">{group.name}</h3>
          <div className="grid grid-cols-[repeat(auto-fill,minmax(11rem,1fr))] gap-2">
            {group.specs.map((spec) => (
              <button
                key={spec.type}
                type="button"
                onClick={() => onAdd(spec)}
                className="rounded-lg border border-line p-3 text-left hover:border-accent/50 hover:bg-white/5"
              >
                <span className="flex items-baseline justify-between gap-2 text-sm font-medium">
                  {spec.name}
                  <span className="shrink-0 text-xs font-normal tabular-nums text-muted">
                    {spec.w} × {spec.h}
                  </span>
                </span>
                <span className="mt-1 block text-xs text-muted">{spec.description}</span>
              </button>
            ))}
          </div>
        </section>
      ))}
    </Card>
  )
}
