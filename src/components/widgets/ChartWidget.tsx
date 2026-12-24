import type { ReactNode } from 'react'
import { fmtRate, fmtTemp } from '../../lib/format'
import type { Widget } from '../../lib/panel'
import type { PreviewData, StatsPoint } from '../../lib/preview'
import BigValue from './BigValue'
import { text } from './options'
import Sparkline from './Sparkline'
import WidgetCard, { WidgetLabel } from './WidgetCard'

const SPAN_MS = 60 * 60_000

const cpuLoad = (p: StatsPoint) => p.cpuLoadPct
const gpuLoad = (p: StatsPoint) => p.gpuLoadPct
const down = (p: StatsPoint) => p.downBps
const up = (p: StatsPoint) => p.upBps

interface Series {
  pick: (point: StatsPoint) => number | null
  color: string
  /** The current value, shown large. */
  value: string
}

interface FrameProps {
  label: string
  /** The hardware's name, and its other readings for the chip. */
  name?: string
  chip?: string[]
  max: number
  series: Series[]
  data: PreviewData
}

function Frame({ label, name, chip = [], max, series, data }: FrameProps) {
  const single = series.length === 1
  return (
    <WidgetCard>
      <div className="absolute inset-x-0 bottom-0 h-2/3">
        {[25, 50, 75].map((top) => (
          <div
            key={top}
            className="absolute inset-x-0 h-px bg-line/70"
            style={{ top: `${top}%` }}
          />
        ))}
        {series.map(({ pick, color }) => (
          <Sparkline
            key={color}
            history={data.history}
            pick={pick}
            color={color}
            max={max}
            spanMs={SPAN_MS}
            className="h-full"
          />
        ))}
      </div>
      <div className="relative flex items-center gap-[2.5cqw]">
        <WidgetLabel color={series[0].color}>{label}</WidgetLabel>
        <span className="min-w-0 flex-1 truncate text-right text-[clamp(8px,5.8cqmin,13px)] text-muted">
          {name}
        </span>
        {chip.length > 0 && (
          <span className="shrink-0 rounded-full border border-line bg-bg/60 px-[0.7em] py-[0.2em] text-[clamp(8px,5.6cqmin,12px)] tabular-nums">
            {chip.join(' · ')}
          </span>
        )}
      </div>
      <div className="relative mt-[2cqh] flex flex-wrap gap-x-[4cqw] gap-y-[1cqh]">
        {series.map(({ value, color }, i) => (
          <Reading key={color} color={color} arrow={single ? null : i === 0 ? '↓' : '↑'}>
            <BigValue
              text={value}
              className={single ? 'text-[min(23cqh,16cqw)]' : 'text-[min(17cqh,9cqw)]'}
            />
          </Reading>
        ))}
      </div>
    </WidgetCard>
  )
}

function Reading({
  color,
  arrow,
  children,
}: {
  color: string
  arrow: string | null
  children: ReactNode
}) {
  return (
    <span className="flex items-baseline gap-[1cqw]">
      {arrow && (
        <span className="text-[min(13cqh,7cqw)] leading-none" style={{ color }}>
          {arrow}
        </span>
      )}
      {children}
    </span>
  )
}

const percent = (value: number | null | undefined) =>
  value == null ? '—' : `${Math.round(value)}%`

/** The readings the computer has; a missing one is left out of the chip. */
const chipOf = (tempC: number | null | undefined, powerW?: number | null) => [
  ...(tempC == null ? [] : [fmtTemp(tempC)]),
  ...(powerW == null ? [] : [`${Math.round(powerW)} W`]),
]

export default function ChartWidget({ widget, data }: { widget: Widget; data: PreviewData }) {
  const { stats, history } = data
  switch (text(widget.options, 'source')) {
    case 'gpu':
      return (
        <Frame
          label="GPU"
          name={stats?.gpu?.name}
          chip={chipOf(stats?.gpu?.tempC, stats?.gpu?.powerW)}
          max={100}
          series={[
            { pick: gpuLoad, color: 'var(--color-gpu)', value: percent(stats?.gpu?.loadPct) },
          ]}
          data={data}
        />
      )
    case 'net':
      return (
        <Frame
          label="Network"
          max={Math.max(1, ...history.map((p) => Math.max(p.downBps ?? 0, p.upBps ?? 0)))}
          series={[
            { pick: down, color: 'var(--color-net)', value: fmtRate(stats?.net.downBps ?? null) },
            { pick: up, color: 'var(--color-netup)', value: fmtRate(stats?.net.upBps ?? null) },
          ]}
          data={data}
        />
      )
    default:
      return (
        <Frame
          label="CPU"
          name={stats?.cpu.name}
          chip={chipOf(stats?.cpu.tempC, stats?.cpu.powerW)}
          max={100}
          series={[
            { pick: cpuLoad, color: 'var(--color-cpu)', value: percent(stats?.cpu.loadPct) },
          ]}
          data={data}
        />
      )
  }
}
