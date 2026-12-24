import type { ReactNode } from 'react'

/**
 * Stacks rows and shows only those that fit whole: a row without room wraps into a second
 * column, which lies outside the box. Every row must be `w-full shrink-0`.
 */
export default function FittingRows({ children }: { children: ReactNode }) {
  return (
    <ul className="mt-[3cqh] flex min-h-0 flex-1 flex-col flex-wrap content-start overflow-hidden">
      {children}
    </ul>
  )
}
