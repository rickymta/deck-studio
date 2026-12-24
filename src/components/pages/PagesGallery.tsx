import { useEffect, useState } from 'react'
import type { PanelPage } from '../../lib/panel'
import { getPanel } from '../../lib/panelApi'
import { usePreviewData } from '../../lib/usePreviewData'
import Alert from '../Alert'
import PagePreview from '../widgets/PagePreview'

/** Every page of the panel, read-only. */
export default function PagesGallery({ active }: { active: boolean }) {
  const [pages, setPages] = useState<PanelPage[]>([])
  const [failure, setFailure] = useState<string | null>(null)
  const data = usePreviewData(active)

  useEffect(() => {
    let mounted = true
    getPanel()
      .then((panel) => {
        if (mounted) setPages(panel.pages)
      })
      .catch((e: unknown) => {
        if (mounted) setFailure(String(e))
      })
    return () => {
      mounted = false
    }
  }, [])

  return (
    <div className="max-w-[960px] space-y-6">
      <Alert message={failure} />
      {pages.map((page, index) => (
        <section key={page.id} aria-label={page.name}>
          <h2 className="mb-2 font-semibold">{page.name}</h2>
          <PagePreview page={page} data={data} position={{ index, count: pages.length }} />
        </section>
      ))}
    </div>
  )
}
