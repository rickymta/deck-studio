import type { ComponentProps } from 'react'

interface Props extends ComponentProps<'div'> {
  /** Place of the page among the pages the phone shows, for the dots; index -1 lights none. */
  position: { index: number; count: number }
}

/** The phone's screen with its page dots. The other props go to the drawing area of the grid. */
export default function PhoneFrame({ position, className = '', children, ...area }: Props) {
  return (
    <div className="relative aspect-[2/1] w-full select-none overflow-hidden rounded-[24px] border border-line bg-bg bg-[radial-gradient(70%_90%_at_85%_0%,rgb(255_255_255/0.045),transparent_70%)] text-text">
      <div className={`absolute inset-x-[10px] bottom-[18px] top-[10px] ${className}`} {...area}>
        {children}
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
