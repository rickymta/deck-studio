import { useEffect, useRef, type ReactNode } from 'react'
import type { Section, SectionActions, SectionId } from '../../lib/dirty'
import Sidebar from './Sidebar'
import TopBar, { type ShellInfo } from './TopBar'

interface Props {
  /** The sidebar; has `section`. */
  sections: Section[]
  section: SectionId
  onSection: (section: SectionId) => void
  info: ShellInfo
  /** Revert/Save of the open section, or null when it has none. */
  actions: SectionActions | null
  dirty: Record<SectionId, boolean>
  /** The main button of the open section, next to its name. */
  headerAction?: ReactNode
  children: ReactNode
}

export default function AppShell({
  sections,
  section,
  onSection,
  info,
  actions,
  dirty,
  headerAction,
  children,
}: Props) {
  const main = useRef<HTMLElement>(null)
  // The sections share one scroll area: start each at its top.
  useEffect(() => {
    main.current?.scrollTo(0, 0)
  }, [section])
  const { label, description } = sections.find((s) => s.id === section)!
  return (
    <div className="flex h-screen flex-col bg-[radial-gradient(56rem_36rem_at_100%_0%,rgb(45_212_191/0.07),transparent_70%)]">
      <TopBar info={info} actions={actions} onPhones={() => onSection('phones')} />
      <div className="flex min-h-0 flex-1">
        <Sidebar sections={sections} section={section} onSection={onSection} dirty={dirty} />
        <main ref={main} className="min-w-0 flex-1 overflow-y-auto p-6">
          <div className="mb-5 flex items-start justify-between gap-4">
            <div>
              <h1 className="text-2xl font-semibold">{label}</h1>
              <p className="mt-1 text-sm text-muted">{description}</p>
            </div>
            {headerAction}
          </div>
          {children}
        </main>
      </div>
    </div>
  )
}
