import type { Widget } from '../../lib/panel'
import { gridBox } from '../../lib/phoneFrame'
import type { PreviewData } from '../../lib/preview'
import { WidgetPreview } from './index'
import PhoneFrame from './PhoneFrame'

/** Widgets as they look on a phone page of their own, read-only. */
export default function PagePreview({ widgets, data }: { widgets: Widget[]; data: PreviewData }) {
  return (
    <PhoneFrame position={{ index: 0, count: 1 }}>
      {widgets.map((widget) => (
        <div key={widget.id} className="absolute" style={gridBox(widget)}>
          <WidgetPreview widget={widget} data={data} />
        </div>
      ))}
    </PhoneFrame>
  )
}
