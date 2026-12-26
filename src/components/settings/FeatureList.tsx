import { useEffect, useRef, useState, type ReactNode } from 'react'
import { obsStatus, statusLabel, useLive } from '../../lib/obsApi'
import {
  enablePlugin,
  installPlugin,
  pluginsProblem,
  statusText,
  uninstallPlugin,
  type Plugin,
} from '../../lib/plugins'
import type { SettingsTarget } from '../../lib/settingsLink'
import Alert from '../Alert'
import PlacePicker from '../PlacePicker'
import Button from '../ui/Button'
import Card from '../ui/Card'
import Pill from '../ui/Pill'
import Toggle from '../ui/Toggle'
import ObsForm from './ObsForm'

/** A feature that another page asked for; `turn` tells two requests apart. */
export interface Wanted {
  target: SettingsTarget
  turn: number
}

interface Props {
  /** Null until they are known. */
  plugins: Plugin[] | null
  /** Why they cannot be read, if so. */
  failure: string | null
  wanted: Wanted | null
}

/** Installs, removes and turns on and off the features, and sets up OBS and the weather. */
export default function FeatureList({ plugins, failure, wanted }: Props) {
  const [problem, setProblem] = useState<string | null>(null)
  const obs = useLive(obsStatus, 'obs-status')
  useEffect(() => {
    pluginsProblem()
      .then(setProblem)
      // Then the list fails too, and says so.
      .catch(() => {})
  }, [])

  const settings: Record<SettingsTarget, { status: ReactNode; form: ReactNode }> = {
    obs: {
      status: (
        <>
          <Pill dot={obs?.state === 'connected'}>{statusLabel(obs)}</Pill>
          {obs?.detail && obs.state !== 'connected' && (
            <span className="text-xs text-muted">{obs.detail}</span>
          )}
        </>
      ),
      form: <ObsForm />,
    },
    weather: { status: null, form: <PlacePicker /> },
  }
  // The ones to install come first, as in the agent's list.
  const ordered = [...(plugins ?? [])].sort((a, b) => Number(a.builtIn) - Number(b.builtIn))
  return (
    <Card
      title="Features"
      description="Turned off, a feature stops working in the background, and phones do not get its widgets and buttons. Your pages, buttons and settings stay as they are."
    >
      <Alert message={failure} />
      <Alert message={problem} />
      <ul className="divide-y divide-line">
        {ordered.map((plugin) => {
          const own = Object.hasOwn(settings, plugin.id)
            ? settings[plugin.id as SettingsTarget]
            : null
          return (
            <FeatureItem
              key={plugin.id}
              plugin={plugin}
              status={own?.status}
              form={own?.form}
              turn={wanted?.target === plugin.id ? wanted.turn : 0}
            />
          )
        })}
      </ul>
    </Card>
  )
}

interface ItemProps {
  plugin: Plugin
  status?: ReactNode
  /** Its own settings, shown when the row is opened. */
  form?: ReactNode
  /** A new number opens the row and brings it into view; 0 for none. */
  turn: number
}

function FeatureItem({ plugin, status: extra, form, turn }: ItemProps) {
  const [busy, setBusy] = useState(false)
  const [failure, setFailure] = useState<string | null>(null)
  const [open, setOpen] = useState(false)
  const [seen, setSeen] = useState(0)
  const row = useRef<HTMLLIElement>(null)
  const { id, name, installed, enabled, status } = plugin
  if (turn !== seen) {
    setSeen(turn)
    setOpen(turn !== 0)
  }
  useEffect(() => {
    if (turn === 0) return
    // After the shell has scrolled the new page to its top.
    const frame = requestAnimationFrame(() => row.current?.scrollIntoView({ block: 'start' }))
    return () => cancelAnimationFrame(frame)
  }, [turn])

  const run = (command: Promise<void>) => {
    setBusy(true)
    setFailure(null)
    command.catch((e: unknown) => setFailure(String(e))).finally(() => setBusy(false))
  }
  const waiting = busy || status === 'installing'
  const expandable = form !== undefined && enabled

  return (
    <li ref={row} className="scroll-mt-4 py-3 last:pb-0">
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
        {expandable && (
          <>
            {extra}
            <Button
              aria-expanded={open}
              aria-label={`${name} settings`}
              onClick={() => setOpen(!open)}
            >
              {open ? 'Close' : id === 'weather' ? 'City…' : 'Set up…'}
            </Button>
          </>
        )}
      </div>
      {expandable && open && (
        <div className="mt-3 max-w-3xl rounded-lg border border-line bg-bg/50 p-4">{form}</div>
      )}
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
