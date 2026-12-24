import { fmtGb, fmtRate, fmtTemp } from '../../lib/format'
import type { Widget } from '../../lib/panel'
import { recentMax, type PreviewData, type StatsPoint, type StatsSnapshot } from '../../lib/preview'
import { tempColor } from '../../lib/tempColor'
import BigValue from './BigValue'
import { flag, text } from './options'
import Sparkline from './Sparkline'
import WidgetCard, { WidgetLabel } from './WidgetCard'

const SPAN_MS = 10 * 60_000

/** The big number with its unit (and its own colour), and the muted line under it. */
interface Reading {
  value: string
  sub: string
  color?: string
}

interface Source {
  label: string
  color: string
  read: (stats: StatsSnapshot) => Reading
  pick: (point: StatsPoint) => number | null
  /** Top of the chart; null fits it to the part of the history it shows. */
  max: number | null
}

const percent = (value: number | null | undefined) =>
  value == null ? '—' : `${Math.round(value)}%`

const SOURCES: Record<string, Source> = {
  cpu: {
    label: 'CPU',
    color: 'var(--color-cpu)',
    read: ({ cpu }) => ({ value: percent(cpu.loadPct), sub: fmtTemp(cpu.tempC) }),
    pick: (p) => p.cpuLoadPct,
    max: 100,
  },
  gpu: {
    label: 'GPU',
    color: 'var(--color-gpu)',
    read: ({ gpu }) => ({
      value: percent(gpu?.loadPct),
      sub: [
        fmtTemp(gpu?.tempC ?? null),
        ...(gpu?.powerW == null ? [] : [`${Math.round(gpu.powerW)} W`]),
      ].join(' · '),
    }),
    pick: (p) => p.gpuLoadPct,
    max: 100,
  },
  ram: {
    label: 'RAM',
    color: 'var(--color-ram)',
    read: ({ ram }) => {
      const [used, total] = fmtGb(ram.usedMB, ram.totalMB).split(' / ')
      return { value: `${used} ${total.split(' ')[1]}`, sub: `/ ${total}` }
    },
    pick: (p) => p.ramPct,
    max: 100,
  },
  net: {
    label: 'Network',
    color: 'var(--color-net)',
    read: ({ net }) => ({ value: fmtRate(net.downBps), sub: `↑ ${fmtRate(net.upBps)}` }),
    pick: (p) => p.downBps,
    max: null,
  },
  cpuTemp: {
    label: 'CPU temp',
    color: 'var(--color-cpu)',
    read: ({ cpu }) => ({
      value: fmtTemp(cpu.tempC),
      sub: `${percent(cpu.loadPct)} load`,
      color: tempColor(cpu.tempC),
    }),
    pick: (p) => p.cpuTempC,
    max: 100,
  },
  gpuTemp: {
    label: 'GPU temp',
    color: 'var(--color-gpu)',
    read: ({ gpu }) => ({
      value: fmtTemp(gpu?.tempC ?? null),
      sub: `${percent(gpu?.loadPct)} load`,
      color: tempColor(gpu?.tempC ?? null),
    }),
    pick: (p) => p.gpuTempC,
    max: 100,
  },
}

export default function MetricWidget({ widget, data }: { widget: Widget; data: PreviewData }) {
  const source = SOURCES[text(widget.options, 'source')] ?? SOURCES.cpu
  const { value, sub, color }: Reading = data.stats
    ? source.read(data.stats)
    : { value: '—', sub: '' }
  const chart = flag(widget.options, 'chart', true)
  const low = widget.h < 2
  const max = source.max ?? recentMax(data.history, source.pick, SPAN_MS)

  return (
    <WidgetCard>
      {chart && (
        <Sparkline
          history={data.history}
          pick={source.pick}
          color={source.color}
          max={max}
          spanMs={SPAN_MS}
          className={low ? 'h-[28%] opacity-60' : 'h-[32%]'}
        />
      )}
      <div className="relative flex min-h-0 flex-1 flex-col">
        <div className="flex items-baseline justify-between gap-[3cqw]">
          <WidgetLabel color={source.color}>{source.label}</WidgetLabel>
          {low && (
            <span className="min-w-0 truncate text-[clamp(8px,13cqmin,12px)] tabular-nums text-muted">
              {sub}
            </span>
          )}
        </div>
        <BigValue text={value} color={color} className="mt-[5cqh] text-[min(33cqh,21cqw)]" />
        {!low && (
          <span className="mt-[3.5cqh] truncate text-[clamp(9px,8cqmin,16px)] tabular-nums text-muted">
            {sub}
          </span>
        )}
      </div>
    </WidgetCard>
  )
}
