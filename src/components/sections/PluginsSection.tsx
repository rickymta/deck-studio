import { useEffect, useState } from 'react'
import {
  enablePlugin,
  installPlugin,
  pluginsProblem,
  statusText,
  uninstallPlugin,
  type Plugin,
} from '../../lib/plugins'
import Alert from '../Alert'
import Button from '../ui/Button'
import Card from '../ui/Card'
import Pill from '../ui/Pill'
import Toggle from '../ui/Toggle'

interface Props {
  /** Null until they are known. */
  plugins: Plugin[] | null
  /** Why they cannot be read, if so. */
  failure: string | null
}

/** Installs, removes and turns on and off the plugins. */
export default function PluginsSection({ plugins, failure }: Props) {
  const [problem, setProblem] = useState<string | null>(null)
  useEffect(() => {
    pluginsProblem()
      .then(setProblem)
      // Then the list fails too, and says so.
      .catch(() => {})
  }, [])

  const rows = (list: Plugin[]) => (
    <ul className="divide-y divide-line">
      {list.map((plugin) => (
        <PluginRow key={plugin.id} plugin={plugin} />
      ))}
    </ul>
  )
  return (
    <div className="space-y-4">
      <Alert message={failure} />
      <Alert message={problem} />
      {plugins && (
        <>
          <Card
            title="Downloads"
            description="Installed only when you want them. They are updated together with DeckStudio."
          >
            {rows(plugins.filter((p) => !p.builtIn))}
          </Card>
          <Card
            title="Parts of DeckStudio"
            description="Turned off, a part stops working in the background, and phones do not get its widgets and buttons. Your pages, buttons and settings stay as they are."
          >
            {rows(plugins.filter((p) => p.builtIn))}
          </Card>
        </>
      )}
    </div>
  )
}

function PluginRow({ plugin }: { plugin: Plugin }) {
  const [busy, setBusy] = useState(false)
  const [failure, setFailure] = useState<string | null>(null)
  const { id, name, installed, enabled, status } = plugin

  const run = (command: Promise<void>) => {
    setBusy(true)
    setFailure(null)
    command.catch((e: unknown) => setFailure(String(e))).finally(() => setBusy(false))
  }
  const waiting = busy || status === 'installing'

  return (
    <li className="py-3 first:pt-0 last:pb-0">
      <div className="flex flex-wrap items-center gap-3">
        <div className="min-w-0 flex-1">
          {installed ? (
            <Toggle
              label={name}
              checked={enabled}
              disabled={waiting}
              onChange={(on) => run(enablePlugin(id, on))}
            />
          ) : (
            <h3 className="text-sm">{name}</h3>
          )}
          <p className="mt-1 text-sm text-muted">{plugin.description}</p>
        </div>
        {!plugin.builtIn && (
          <>
            <span role="status">
              <Pill dot={installed ? status === 'running' : undefined}>{statusText(plugin)}</Pill>
            </span>
            {status === 'failed' && enabled && (
              <Button disabled={waiting} onClick={() => run(enablePlugin(id, true))}>
                Try again
              </Button>
            )}
            {installed ? (
              <Button
                variant="danger"
                aria-label={`Remove ${name}`}
                disabled={waiting}
                onClick={() => run(uninstallPlugin(id))}
              >
                Remove
              </Button>
            ) : (
              plugin.supported && (
                <Button
                  variant="primary"
                  aria-label={`Install ${name}`}
                  disabled={waiting}
                  onClick={() => run(installPlugin(id))}
                >
                  Install
                </Button>
              )
            )}
          </>
        )}
      </div>
      {!plugin.builtIn && waiting && (
        <p className="mt-2 text-xs text-muted">
          Windows may ask whether to allow changes. If nothing seems to happen, look for a blinking
          icon in the taskbar.
        </p>
      )}
      <Alert message={failure ?? plugin.error} />
    </li>
  )
}
