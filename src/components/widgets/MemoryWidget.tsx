import { fmtDisk, fmtGb } from '../../lib/format'
import type { PreviewData } from '../../lib/preview'
import Bar from './Bar'
import WidgetCard, { WidgetLabel } from './WidgetCard'

const MAX_DISKS = 4
const NEARLY_FULL = 0.9

const share = (used: number | null, total: number | null) =>
  used !== null && total ? used / total : 0

interface RowProps {
  label: string
  color: string
  usedMb: number | null
  totalMb: number | null
}

function Row({ label, color, usedMb, totalMb }: RowProps) {
  const [used, total] = fmtGb(usedMb, totalMb).split(' / ')
  return (
    <div>
      <div className="flex items-baseline justify-between gap-[3cqw]">
        <WidgetLabel color={color}>{label}</WidgetLabel>
        <span className="truncate text-[clamp(12px,min(12cqh,7cqw),28px)] font-light leading-none tabular-nums">
          {used}
          {total && <span className="text-[0.62em] font-normal text-muted"> / {total}</span>}
        </span>
      </div>
      <Bar
        value={share(usedMb, totalMb)}
        color={color}
        className="mt-[3cqh] h-[clamp(4px,4.5cqh,10px)]"
      />
    </div>
  )
}

export default function MemoryWidget({ data }: { data: PreviewData }) {
  const { stats } = data
  const disks = stats?.disks.slice(0, MAX_DISKS) ?? []
  return (
    <WidgetCard className="justify-between">
      <Row
        label="RAM"
        color="var(--color-ram)"
        usedMb={stats?.ram.usedMB ?? null}
        totalMb={stats?.ram.totalMB ?? null}
      />
      <Row
        label="VRAM"
        color="var(--color-gpu)"
        usedMb={stats?.gpu?.vramUsedMB ?? null}
        totalMb={stats?.gpu?.vramTotalMB ?? null}
      />
      {disks.length > 0 && (
        <div className="flex gap-[4cqw] text-[clamp(8px,min(6cqh,4cqw),13px)] tabular-nums">
          {disks.map((disk) => {
            const used = share(disk.usedGB, disk.totalGB)
            return (
              <div key={disk.name} className="min-w-0 flex-1">
                <div className="flex justify-between gap-[1.5cqw]">
                  <span className="shrink-0">{disk.name}</span>
                  <span className="truncate text-muted">
                    {disks.length > 2
                      ? `${Math.round(used * 100)}%`
                      : fmtDisk(disk.usedGB, disk.totalGB)}
                  </span>
                </div>
                <Bar
                  value={used}
                  color={used >= NEARLY_FULL ? 'var(--color-danger)' : 'var(--color-muted)'}
                  className="mt-[2cqh] h-[clamp(3px,2.5cqh,5px)]"
                />
              </div>
            )
          })}
        </div>
      )}
    </WidgetCard>
  )
}
