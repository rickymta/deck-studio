type Kind = 'clear' | 'partly' | 'cloudy' | 'fog' | 'drizzle' | 'rain' | 'snow' | 'storm'

/** WMO weather code to icon, the same mapping as the phone's `WeatherIcons.kt`. */
function kindOf(code: number): Kind {
  if (code === 0) return 'clear'
  if (code === 1 || code === 2) return 'partly'
  if (code === 45 || code === 48) return 'fog'
  if (code >= 51 && code <= 57) return 'drizzle'
  if ((code >= 61 && code <= 67) || (code >= 80 && code <= 82)) return 'rain'
  if ((code >= 71 && code <= 77) || code === 85 || code === 86) return 'snow'
  if (code >= 95 && code <= 99) return 'storm'
  return 'cloudy'
}

const SUN = '#F5B942'
const RAIN = '#22D3EE'

function SunOrMoon({ isDay }: { isDay: boolean }) {
  if (!isDay) return <path d="M27 6a13 13 0 1 0 15 18A11 11 0 0 1 27 6z" fill="#CFD6E6" />
  return (
    <g stroke={SUN} strokeWidth={2.6} strokeLinecap="round">
      <circle cx={24} cy={24} r={8.5} fill={SUN} stroke="none" />
      {Array.from({ length: 8 }, (_, i) => (
        <path key={i} d="M24 11V7" transform={`rotate(${i * 45} 24 24)`} />
      ))}
    </g>
  )
}

const Cloud = () => (
  <path d="M14 35a8 8 0 0 1-.6-16A11 11 0 0 1 34.3 17.5A8.8 8.8 0 0 1 35 35z" fill="#AEB7C9" />
)

const BELOW: Partial<Record<Kind, React.ReactNode>> = {
  fog: <path d="M11 38h26M15 44h18" stroke="#AEB7C9" />,
  drizzle: <path d="M16 38l-1 3M24 38l-1 3M32 38l-1 3" stroke={RAIN} />,
  rain: <path d="M16.5 37l-2.5 7M24.5 37l-2.5 7M32.5 37l-2.5 7" stroke={RAIN} />,
  snow: (
    <path
      d="M15 40h.01M24 40h.01M33 40h.01M19.5 45h.01M28.5 45h.01"
      stroke="#E8ECF4"
      strokeWidth={4}
    />
  ),
  storm: <path d="M26 31l-6 8h5l-2 7l7-9h-5z" fill={SUN} stroke={SUN} strokeWidth={1} />,
}

export default function WeatherIcon({
  code,
  isDay = true,
  className = '',
}: {
  code: number
  isDay?: boolean
  className?: string
}) {
  const kind = kindOf(code)
  return (
    <svg viewBox="0 0 48 48" aria-hidden className={`shrink-0 ${className}`}>
      {kind === 'clear' && <SunOrMoon isDay={isDay} />}
      {kind === 'partly' && (
        <>
          <g transform="translate(-3 -4) scale(0.85)">
            <SunOrMoon isDay={isDay} />
          </g>
          <g transform="translate(7 10) scale(0.82)">
            <Cloud />
          </g>
        </>
      )}
      {kind === 'cloudy' && <Cloud />}
      {BELOW[kind] && (
        <>
          <g transform="translate(0 -4)">
            <Cloud />
          </g>
          <g fill="none" strokeWidth={2.6} strokeLinecap="round" strokeLinejoin="round">
            {BELOW[kind]}
          </g>
        </>
      )}
    </svg>
  )
}
