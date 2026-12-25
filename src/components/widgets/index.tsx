import type { Widget } from '../../lib/panel'
import type { PreviewData } from '../../lib/preview'
import BatteryWidget from './BatteryWidget'
import CalendarWidget from './CalendarWidget'
import ChartWidget from './ChartWidget'
import ClockWidget from './ClockWidget'
import CountdownWidget from './CountdownWidget'
import DeckWidget from './DeckWidget'
import MediaWidget from './MediaWidget'
import MemoryWidget from './MemoryWidget'
import MetricWidget from './MetricWidget'
import NoteWidget from './NoteWidget'
import ProcessesWidget from './ProcessesWidget'
import SpeakerWidget from './SpeakerWidget'
import TodoWidget from './TodoWidget'
import WeatherWidget from './WeatherWidget'
import WidgetCard, { WidgetEmpty } from './WidgetCard'
import WorldClockWidget from './WorldClockWidget'

/** A widget as the phone draws it, filling its parent. */
export function WidgetPreview({ widget, data }: { widget: Widget; data: PreviewData }) {
  switch (widget.type) {
    case 'clock':
      return <ClockWidget widget={widget} data={data} />
    case 'worldClock':
      return <WorldClockWidget widget={widget} data={data} />
    case 'countdown':
      return <CountdownWidget widget={widget} data={data} />
    case 'calendar':
      return <CalendarWidget widget={widget} data={data} />
    case 'weather':
      return <WeatherWidget widget={widget} data={data} />
    case 'todo':
      return <TodoWidget widget={widget} data={data} />
    case 'note':
      return <NoteWidget widget={widget} />
    case 'battery':
      return <BatteryWidget widget={widget} data={data} />
    case 'metric':
      return <MetricWidget widget={widget} data={data} />
    case 'chart':
      return <ChartWidget widget={widget} data={data} />
    case 'memory':
      return <MemoryWidget data={data} />
    case 'processes':
      return <ProcessesWidget widget={widget} data={data} />
    case 'media':
      return <MediaWidget widget={widget} data={data} />
    case 'speaker':
      return <SpeakerWidget widget={widget} />
    case 'deck':
      return <DeckWidget widget={widget} data={data} />
    default:
      return (
        <WidgetCard>
          <WidgetEmpty>{widget.type}</WidgetEmpty>
        </WidgetCard>
      )
  }
}
