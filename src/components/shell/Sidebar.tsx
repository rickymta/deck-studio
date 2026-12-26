import type { Section, SectionId } from '../../lib/dirty'

const ICONS: Record<SectionId, string> = {
  pages: 'M4 5h16v14H4zM4 10h16M12 10v9',
  buttons: 'M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4zM14 14h6v6h-6z',
  phones: 'M7 3h10v18H7zM11 18h2',
  todos: 'M4 6l1.5 1.5L8 5M4 12l1.5 1.5L8 11M4 18l1.5 1.5L8 17M12 6h8M12 12h8M12 18h8',
  settings: 'M4 7h10M18 7h2M14 5v4M4 17h2M10 17h10M6 15v4M4 12h4M12 12h8M8 10v4',
}

function SectionIcon({ id }: { id: SectionId }) {
  return (
    <svg
      viewBox="0 0 24 24"
      width={18}
      height={18}
      fill="none"
      stroke="currentColor"
      strokeWidth={1.8}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden
      className="shrink-0"
    >
      <path d={ICONS[id]} />
    </svg>
  )
}

interface Props {
  sections: Section[]
  section: SectionId
  onSection: (section: SectionId) => void
  dirty: Record<SectionId, boolean>
}

export default function Sidebar({ sections, section, onSection, dirty }: Props) {
  return (
    <nav aria-label="Sections" className="w-50 shrink-0 space-y-1 border-r border-line p-3">
      {sections.map(({ id, label }) => (
        <button
          key={id}
          type="button"
          aria-current={section === id ? 'page' : undefined}
          onClick={() => onSection(id)}
          className={`flex w-full items-center gap-3 rounded-lg border px-3 py-2 text-left text-sm ${
            section === id
              ? 'border-line bg-card text-text'
              : 'border-transparent text-muted hover:text-text'
          }`}
        >
          <SectionIcon id={id} />
          <span className="flex-1">{label}</span>
          {dirty[id] && (
            <span
              role="img"
              aria-label="unsaved changes"
              title="Unsaved changes"
              className="h-2 w-2 rounded-full bg-warn"
            />
          )}
        </button>
      ))}
    </nav>
  )
}
