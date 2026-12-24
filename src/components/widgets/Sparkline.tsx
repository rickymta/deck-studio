import { memo } from 'react'
import type { StatsPoint } from '../../lib/preview'

interface Props {
  history: StatsPoint[]
  /** The reading to draw; pass a constant function, so the chart is redrawn only for new data. */
  pick: (point: StatsPoint) => number | null
  color: string
  /** The value at the top edge. */
  max: number
  spanMs: number
  className?: string
}

/** Runs of consecutive readings as chart coordinates (0–100); a missing reading splits them. */
function runs({ history, pick, max, spanMs }: Props): [x: number, y: number][][] {
  const end = history.at(-1)?.t ?? 0
  const out: [number, number][][] = [[]]
  for (const point of history) {
    const x = 100 * (1 - (end - point.t) / spanMs)
    if (x < 0) continue
    const value = pick(point)
    if (value === null) {
      out.push([])
      continue
    }
    const level = max > 0 ? Math.min(1, Math.max(0, value / max)) : 0
    out[out.length - 1].push([x, 99 - 98 * level])
  }
  return out.filter((run) => run.length > 1)
}

/** The last `spanMs` of a reading: a line over a soft fill, stretched over its box. */
function Sparkline(props: Props) {
  const { color, className = '' } = props
  return (
    <svg
      viewBox="0 0 100 100"
      preserveAspectRatio="none"
      aria-hidden
      className={`pointer-events-none absolute inset-x-0 bottom-0 w-full ${className}`}
    >
      {runs(props).map((run, i) => {
        const line = run.map(([x, y]) => `${x.toFixed(2)} ${y.toFixed(2)}`).join('L')
        return (
          <g key={i}>
            <path
              d={`M${run[0][0].toFixed(2)} 100L${line}L${run[run.length - 1][0].toFixed(2)} 100Z`}
              fill={color}
              fillOpacity={0.15}
            />
            <path
              d={`M${line}`}
              fill="none"
              stroke={color}
              strokeWidth={2}
              strokeLinejoin="round"
              vectorEffect="non-scaling-stroke"
            />
          </g>
        )
      })}
    </svg>
  )
}

export default memo(Sparkline)
