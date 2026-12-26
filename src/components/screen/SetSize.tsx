import type { PageConfig } from '../../lib/deck'
import Select from '../ui/Select'

const SIZES = [1, 2, 3, 4, 5, 6, 7, 8].map((n) => ({ value: String(n), label: String(n) }))

interface Props {
  set: PageConfig
  onChange: (rows: number, cols: number) => void
}

/** How many rows and columns a button set has. */
export default function SetSize({ set, onChange }: Props) {
  const size = (label: string, value: number, change: (n: number) => void) => (
    <label className="flex items-center gap-2 text-sm">
      {label}
      <Select
        value={String(value)}
        options={SIZES}
        onChange={(next) => change(Number(next))}
        aria-label={label}
      />
    </label>
  )
  return (
    <div className="flex flex-wrap items-center gap-4">
      {size('Rows', set.rows, (rows) => onChange(rows, set.cols))}
      {size('Columns', set.cols, (cols) => onChange(set.rows, cols))}
    </div>
  )
}
