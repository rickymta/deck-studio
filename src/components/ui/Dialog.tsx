import { useEffect, useId, useRef, type ReactNode } from 'react'

interface Props {
  open: boolean
  title: string
  /** Called when the user dismisses the dialog (Esc or a click outside). */
  onClose: () => void
  children: ReactNode
  /** Buttons, right-aligned at the bottom. */
  footer?: ReactNode
}

/** Modal dialog on the native `<dialog>`, which traps focus and closes on Esc. */
export default function Dialog({ open, title, onClose, children, footer }: Props) {
  const ref = useRef<HTMLDialogElement>(null)
  const titleId = useId()
  // Whether the press under way began on the backdrop, which is the `<dialog>` itself.
  const pressedBackdrop = useRef(false)
  useEffect(() => {
    const el = ref.current
    if (!el) return
    if (open && !el.open) el.showModal()
    if (!open && el.open) el.close()
  }, [open])
  return (
    <dialog
      ref={ref}
      aria-labelledby={titleId}
      onCancel={(e) => {
        // Stay controlled: the parent decides by changing `open`.
        e.preventDefault()
        onClose()
      }}
      onClose={(e) => {
        // The browser closed it without asking (a second Esc does): tell the parent.
        if (open && !e.currentTarget.open) onClose()
      }}
      onPointerDown={(e) => {
        pressedBackdrop.current = e.target === e.currentTarget
      }}
      onClick={(e) => {
        if (e.target === e.currentTarget && pressedBackdrop.current) onClose()
      }}
      className="m-auto w-full max-w-lg rounded-card border border-line bg-card text-text backdrop:bg-black/60"
    >
      {open && (
        <div className="p-5">
          <h2 id={titleId} className="text-lg font-semibold">
            {title}
          </h2>
          <div className="mt-3">{children}</div>
          {footer && <div className="mt-5 flex justify-end gap-2">{footer}</div>}
        </div>
      )}
    </dialog>
  )
}
