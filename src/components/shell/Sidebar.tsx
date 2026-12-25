import type { Section, SectionId } from '../../lib/dirty'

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
          className={`flex w-full items-center justify-between rounded-lg border px-3 py-2 text-left text-sm ${
            section === id
              ? 'border-line bg-card text-text'
              : 'border-transparent text-muted hover:text-text'
          }`}
        >
          {label}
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
