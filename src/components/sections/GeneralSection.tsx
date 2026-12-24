import { configDir, join } from '@tauri-apps/api/path'
import { disable, enable, isEnabled } from '@tauri-apps/plugin-autostart'
import { useEffect, useState, type ReactNode } from 'react'
import Alert from '../Alert'
import Card from '../ui/Card'
import Toggle from '../ui/Toggle'

function Row({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="flex flex-wrap items-baseline justify-between gap-x-6 gap-y-1 py-2.5">
      <dt className="text-muted">{label}</dt>
      <dd className="select-text break-all font-mono">{children}</dd>
    </div>
  )
}

interface Props {
  port: number | null
  version: string | null
}

export default function GeneralSection({ port, version }: Props) {
  const [autostart, setAutostart] = useState<boolean | null>(null)
  const [autostartFailure, setAutostartFailure] = useState<string | null>(null)
  const [folder, setFolder] = useState<string | null>(null)
  const [folderFailure, setFolderFailure] = useState<string | null>(null)

  useEffect(() => {
    let active = true
    isEnabled()
      .then((enabled) => {
        if (active) setAutostart(enabled)
      })
      .catch((e: unknown) => {
        if (active) setAutostartFailure(String(e))
      })
    // The folder the agent keeps its files in: `<user configuration folder>/DeckStudio`.
    configDir()
      .then((dir) => join(dir, 'DeckStudio'))
      .then((path) => {
        if (active) setFolder(path)
      })
      .catch((e: unknown) => {
        if (active) setFolderFailure(String(e))
      })
    return () => {
      active = false
    }
  }, [])

  const toggleAutostart = (next: boolean) => {
    setAutostartFailure(null)
    ;(next ? enable() : disable())
      .then(() => setAutostart(next))
      .catch((e: unknown) => setAutostartFailure(String(e)))
  }

  return (
    <div className="max-w-3xl space-y-4">
      <Card title="Startup">
        <Toggle
          label="Start with system"
          checked={autostart ?? false}
          disabled={autostart === null}
          onChange={toggleAutostart}
        />
        <Alert message={autostartFailure} />
      </Card>
      <Card title="About">
        <dl className="divide-y divide-line text-sm">
          <Row label="Port">{port ?? '—'}</Row>
          <Row label="Version">{version ?? '—'}</Row>
          <Row label="Configuration folder">{folder ?? '—'}</Row>
        </dl>
        <Alert message={folderFailure} />
      </Card>
    </div>
  )
}
