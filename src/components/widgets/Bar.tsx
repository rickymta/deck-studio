/** A thin rounded progress bar; `value` is 0–1. */
export default function Bar({
  value,
  color,
  className = '',
}: {
  value: number
  color: string
  className?: string
}) {
  const pct = Math.min(100, Math.max(0, value * 100))
  return (
    <div className={`overflow-hidden rounded-full bg-line ${className}`}>
      <div className="h-full rounded-full" style={{ width: `${pct}%`, backgroundColor: color }} />
    </div>
  )
}
