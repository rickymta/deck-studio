import type { PageTemplate } from '../../lib/panel'
import type { PreviewData } from '../../lib/preview'
import Dialog from '../ui/Dialog'
import PagePreview from '../widgets/PagePreview'

interface Props {
  open: boolean
  title: string
  templates: PageTemplate[]
  data: PreviewData
  /** Offers an empty page too, picked as null. */
  blank: boolean
  onPick: (template: PageTemplate | null) => void
  onClose: () => void
}

/** Picks a page template from small live previews. */
export default function TemplateDialog({
  open,
  title,
  templates,
  data,
  blank,
  onPick,
  onClose,
}: Props) {
  const choices = [
    ...(blank ? [{ name: 'Blank', template: null }] : []),
    ...templates.map((template) => ({ name: template.name, template })),
  ]
  return (
    <Dialog open={open} title={title} onClose={onClose}>
      <div className="grid grid-cols-2 gap-3">
        {choices.map(({ name, template }) => (
          <div key={template?.id ?? ''} className="relative rounded-lg border border-line p-2">
            <div aria-hidden inert className="relative aspect-[2/1] overflow-hidden">
              {/* Drawn at four times the size, so the widgets keep their real proportions. */}
              <div className="absolute left-0 top-0 w-[400%] origin-top-left scale-25">
                <PagePreview widgets={template?.widgets ?? []} data={data} />
              </div>
            </div>
            <span aria-hidden className="mt-1.5 block text-center text-sm">
              {name}
            </span>
            <button
              type="button"
              aria-label={name}
              onClick={() => onPick(template)}
              className="absolute inset-0 rounded-lg hover:ring-2 hover:ring-accent"
            />
          </div>
        ))}
      </div>
    </Dialog>
  )
}
