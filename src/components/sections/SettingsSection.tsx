import { disable, enable, isEnabled } from '@tauri-apps/plugin-autostart'
import { useEffect, useState, type ReactNode } from 'react'
import type { Plugin } from '../../lib/plugins'
import Alert from '../Alert'
import NotificationSettings from '../NotificationSettings'
import FeatureList, { type Wanted } from '../settings/FeatureList'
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
  /** The configuration folder in use. */
  folder: string | null
  /** Null until they are known. */
  plugins: Plugin[] | null
  /** Why the plugins cannot be read, if so. */
  failure: string | null
  /** The feature that another page asked for. */
  wanted: Wanted | null
}

export default function SettingsSection({
  port,
  version,
  folder,
  plugins,
  failure,
  wanted,
}: Props) {
  const [autostart, setAutostart] = useState<boolean | null>(null)
  const [autostartFailure, setAutostartFailure] = useState<string | null>(null)

  useEffect(() => {
    let active = true
    isEnabled()
      .then((enabled) => {
        if (active) setAutostart(enabled)
      })
      .catch((e: unknown) => {
        if (active) setAutostartFailure(String(e))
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
    <div className="max-w-5xl space-y-4">
      <Card title="General">
        <Toggle
          label="Start with system"
          checked={autostart ?? false}
          disabled={autostart === null}
          onChange={toggleAutostart}
        />
        <Alert message={autostartFailure} />
      </Card>
      <FeatureList plugins={plugins} failure={failure} wanted={wanted} />
      <NotificationSettings about="battery" />
      <Card title="About">
        <dl className="divide-y divide-line text-sm">
          <Row label="Port">{port ?? '—'}</Row>
          <Row label="Version">{version ?? '—'}</Row>
          <Row label="Configuration folder">{folder ?? '—'}</Row>
        </dl>
      </Card>
    </div>
  )
}
