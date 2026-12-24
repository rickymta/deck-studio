import { weatherLabel } from '../../lib/dashboard'
import { updatedAgo } from '../../lib/format'
import type { Widget } from '../../lib/panel'
import type { PreviewData } from '../../lib/preview'
import { flag } from './options'
import WeatherIcon from './WeatherIcon'
import WidgetCard, { WidgetEmpty, WidgetLabel } from './WidgetCard'

const FORECAST_DAYS = 5
const degrees = (c: number) => `${Math.round(c)}°`

/** `YYYY-MM-DD` as a local short weekday. */
const weekday = (date: string) =>
  new Date(`${date}T00:00`).toLocaleDateString('en-US', { weekday: 'short' })

export default function WeatherWidget({ widget, data }: { widget: Widget; data: PreviewData }) {
  const { weather } = data
  if (!weather) {
    return (
      <WidgetCard>
        <WidgetLabel color="var(--color-accent)">Weather</WidgetLabel>
        <WidgetEmpty>No weather yet</WidgetEmpty>
      </WidgetCard>
    )
  }
  const { current, daily, place } = weather
  const today = daily[0]
  const range = today && `${degrees(today.maxC)} / ${degrees(today.minC)}`

  const age = updatedAgo(weather.updatedAt, data.now)
  const ageLine = age && <div className="truncate text-[0.8em] text-warn">{age}</div>

  if (widget.h < 3) {
    return (
      <WidgetCard bare className="justify-center">
        <div className="flex items-center gap-[2.5cqw]">
          <WeatherIcon
            code={current.code}
            isDay={current.isDay}
            className="size-[min(68cqh,22cqw)]"
          />
          <span className="text-[min(56cqh,17cqw)] font-light leading-none tabular-nums">
            {degrees(current.tempC)}
          </span>
          <div className="ml-[1cqw] min-w-0 text-[clamp(9px,min(20cqh,5.5cqw),17px)]">
            <div className="truncate">{weatherLabel(current.code)}</div>
            <div className="truncate text-muted">
              {place.name}
              {range && ` · ${range}`}
            </div>
            {ageLine}
          </div>
        </div>
      </WidgetCard>
    )
  }

  const forecast = flag(widget.options, 'forecast', true) ? daily.slice(0, FORECAST_DAYS) : []
  return (
    <WidgetCard>
      <WidgetLabel color="var(--color-accent)">{place.name}</WidgetLabel>
      <div className="flex min-h-0 flex-1 items-center gap-[4cqw]">
        <WeatherIcon
          code={current.code}
          isDay={current.isDay}
          className="size-[min(34cqh,24cqw)]"
        />
        <span className="text-[min(28cqh,19cqw)] font-light leading-none tabular-nums">
          {degrees(current.tempC)}
        </span>
        <div className="min-w-0 text-[clamp(9px,min(7cqh,5cqw),17px)]">
          <div className="truncate">{weatherLabel(current.code)}</div>
          <div className="truncate text-muted">{range}</div>
          <div className="truncate text-muted">{Math.round(current.windKmh)} km/h</div>
          {ageLine}
        </div>
      </div>
      {forecast.length > 0 && (
        <div className="flex shrink-0 border-t border-line pt-[4cqh] text-center text-[clamp(8px,min(5cqh,4.2cqw),14px)] tabular-nums">
          {forecast.map((day) => (
            <div key={day.date} className="min-w-0 flex-1">
              <div className="text-muted">{weekday(day.date)}</div>
              <WeatherIcon code={day.code} className="mx-auto my-[1cqh] size-[2em]" />
              <div>{degrees(day.maxC)}</div>
              <div className="text-muted">{degrees(day.minC)}</div>
            </div>
          ))}
        </div>
      )}
    </WidgetCard>
  )
}
