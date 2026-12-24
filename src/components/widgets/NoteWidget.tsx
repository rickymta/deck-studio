import { useLayoutEffect, useRef, useState } from 'react'
import type { Widget } from '../../lib/panel'
import { text } from './options'
import WidgetCard, { WidgetLabel } from './WidgetCard'

export default function NoteWidget({ widget }: { widget: Widget }) {
  const box = useRef<HTMLDivElement>(null)
  const content = useRef<HTMLParagraphElement>(null)
  const [overflows, setOverflows] = useState(false)

  // Whether the text is cut depends on the size of the cell as much as on the text.
  useLayoutEffect(() => {
    const observer = new ResizeObserver(() =>
      setOverflows(content.current!.offsetHeight > box.current!.clientHeight),
    )
    observer.observe(box.current!)
    observer.observe(content.current!)
    return () => observer.disconnect()
  }, [])

  return (
    <WidgetCard>
      <WidgetLabel color="var(--color-accent)">
        {text(widget.options, 'title') || 'Note'}
      </WidgetLabel>
      <div
        ref={box}
        className={`mt-[4cqh] min-h-0 flex-1 overflow-hidden text-[clamp(9px,8.5cqmin,16px)] leading-snug ${overflows ? '[mask-image:linear-gradient(to_top,transparent,black_2em)]' : ''}`}
      >
        <p ref={content} className="whitespace-pre-wrap break-words">
          {text(widget.options, 'text')}
        </p>
      </div>
    </WidgetCard>
  )
}
