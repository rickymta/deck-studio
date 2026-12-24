/** A large light number with its small muted units: "53" "°C", "12" "d" "4" "h". */
export default function BigValue({
  text,
  color,
  className = '',
}: {
  text: string
  /** Of the number; the units stay muted. */
  color?: string
  className?: string
}) {
  // Digits (with their separators) stay large, everything else is a unit.
  const parts = text.match(/[\d.:]+|[^\d.:\s]+/g) ?? []
  const hasDigits = /\d/.test(text)
  return (
    <span
      className={`whitespace-nowrap font-light leading-none tabular-nums ${className}`}
      style={{ color }}
    >
      {parts.map((part, i) =>
        hasDigits && !/\d/.test(part) ? (
          <span key={i} className="ml-[0.12em] mr-[0.3em] text-[0.42em] font-normal text-muted">
            {part}
          </span>
        ) : (
          <span key={i}>{part}</span>
        ),
      )}
    </span>
  )
}
