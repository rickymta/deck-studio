import type { CSSProperties } from 'react'
import { GRID, type PanelPage, type Rect } from '../../lib/panel'
import type { PreviewData } from '../../lib/preview'
import { WidgetPreview } from './index'

const GAP = 8

/** A grid rect inside the drawing area: twelve columns and six rows with a gap between them. */
function placed(rect: Rect): CSSProperties {
  const at = (cells: number, of: number) => `calc((100% + ${GAP}px) * ${cells / of})`
  const size = (cells: number, of: number) => `calc((100% + ${GAP}px) * ${cells / of} - ${GAP}px)`
  return {
    left: at(rect.x, GRID.cols),
    top: at(rect.y, GRID.rows),
    width: size(rect.w, GRID.cols),
    height: size(rect.h, GRID.rows),
  }
}

interface Props {
  page: PanelPage
  data: PreviewData
  /** Place of the page among the phone's pages, for the dots. */
  position?: { index: number; count: number }
}

/** A page as it looks on the phone. */
export default function PagePreview({ page, data, position = { index: 0, count: 1 } }: Props) {
  return (
    <div className="relative aspect-[2/1] w-full select-none overflow-hidden rounded-[24px] border border-line bg-bg bg-[radial-gradient(70%_90%_at_85%_0%,rgb(255_255_255/0.045),transparent_70%)] text-text">
      <div className="absolute inset-x-[10px] bottom-[18px] top-[10px]">
        {page.widgets.map((widget) => (
          <div key={widget.id} className="absolute" style={placed(widget)}>
            <WidgetPreview widget={widget} data={data} />
          </div>
        ))}
      </div>
      <div
        aria-hidden
        className="absolute inset-x-0 bottom-0 flex h-[18px] items-center justify-center gap-[5px]"
      >
        {Array.from({ length: position.count }, (_, i) => (
          <span
            key={i}
            className={`h-[5px] rounded-full ${i === position.index ? 'w-[16px] bg-text/80' : 'w-[5px] bg-muted/40'}`}
          />
        ))}
      </div>
    </div>
  )
}
