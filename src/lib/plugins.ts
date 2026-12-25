// The plugins of the agent: mirrors `PluginInfo` in crates/deckstudio-core/src/plugins.rs and
// the commands of src-tauri/src/plugins_cmd.rs. See protocol/PLUGINS.md.

import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { useCallback, useEffect, useRef, useState } from 'react'
import { ACTION_TYPES, type ActionDef } from './deck'
import { SECTIONS, type Section } from './dirty'
import type { WidgetSpec } from './panel'

export type PluginStatus = 'off' | 'installing' | 'starting' | 'running' | 'failed'

export interface Plugin {
  id: string
  name: string
  description: string
  /** A part of the app, which can only be turned off. */
  builtIn: boolean
  /** Exists for this computer. */
  supported: boolean
  installed: boolean
  enabled: boolean
  status: PluginStatus
  /** What went wrong last. */
  error: string | null
  /** The last `state` a downloaded one sent; its shape is up to the plugin. */
  state: unknown
}

export const listPlugins = () => invoke<Plugin[]>('plugins')
/** Why `plugins.json` cannot be used, if so. */
export const pluginsProblem = () => invoke<string | null>('plugins_problem')
export const installPlugin = (id: string) => invoke<void>('install_plugin', { id })
export const uninstallPlugin = (id: string) => invoke<void>('uninstall_plugin', { id })
/** `on` for one that failed starts it again. */
export const enablePlugin = (id: string, on: boolean) => invoke<void>('enable_plugin', { id, on })
/** Calls a method of a running plugin; rejects with a sentence for the user. */
export const pluginCall = <T = unknown>(id: string, method: string, params: object = {}) =>
  invoke<T>('plugin_call', { id, method, params })

/** Opens a page a plugin needs in the browser; the agent refuses all but the ones it knows. */
export const openLink = (url: string) => invoke<void>('open_link', { url })

/** The plugins, kept up to date; null until they are known. */
export function usePlugins(): { plugins: Plugin[] | null; failure: string | null } {
  const [plugins, setPlugins] = useState<Plugin[] | null>(null)
  const [failure, setFailure] = useState<string | null>(null)
  const asked = useRef(0)
  const load = useCallback(() => {
    // An older answer must not replace a newer one.
    const turn = ++asked.current
    listPlugins()
      .then((next) => {
        if (turn !== asked.current) return
        setPlugins(next)
        setFailure(null)
      })
      .catch((e: unknown) => {
        if (turn === asked.current) setFailure(String(e))
      })
  }, [])
  useEffect(() => {
    let active = true
    let unlisten: (() => void) | undefined
    listen('plugins-changed', load)
      .then((fn) => {
        if (!active) return fn()
        unlisten = fn
        // What changed before the listener was there.
        load()
      })
      .catch((e: unknown) => {
        console.error('plugins-changed listener failed', e)
        if (active) load()
      })
    return () => {
      active = false
      unlisten?.()
    }
  }, [load])
  return { plugins, failure }
}

// ---------------------------------------------------------------- what follows the plugins

/** The parts of the app that are turned off: name by id. */
export type OffPlugins = ReadonlyMap<string, string>

export function offPlugins(plugins: Plugin[] | null): OffPlugins {
  const off = (plugins ?? []).filter((p) => p.builtIn && !p.enabled)
  return new Map(off.map((p) => [p.id, p.name]))
}

/** The sidebar. Until the plugins are known, all parts of the app are there. */
export function visibleSections(plugins: Plugin[] | null): Section[] {
  const off = offPlugins(plugins)
  const works = (id: string) =>
    plugins?.some((p) => p.id === id && ['starting', 'running'].includes(p.status))
  return SECTIONS.flatMap((section) => {
    switch (section.id) {
      case 'audio':
        return off.has('phone-audio') ? [] : [section]
      case 'planner':
        if (!off.has('planner')) return [section]
        // The city of the weather is chosen there too.
        if (off.has('weather')) return []
        return [{ ...section, label: 'Weather', description: 'The city your phone shows.' }]
      case 'webcam':
      case 'microphone':
        return works(section.id) ? [section] : []
      default:
        return [section]
    }
  })
}

/** The plugin that a button with this action belongs to (`ActionDef::plugin` of the agent). */
export function actionPlugin(type: ActionDef['type']): string | null {
  if (type === 'obs') return 'obs'
  return type === 'monitor' ? 'hardware' : null
}

/** The name of the plugin that takes this button away from phones, if one does. */
export const buttonOff = (action: { type: ActionDef['type'] }, off: OffPlugins) =>
  off.get(actionPlugin(action.type) ?? '') ?? null

/** The name of the plugin that takes this widget away from phones, if one does. */
export const widgetOff = (spec: WidgetSpec | undefined, off: OffPlugins) =>
  off.get(spec?.plugin ?? '') ?? null

export const offeredSpecs = (specs: WidgetSpec[], off: OffPlugins) =>
  specs.filter((s) => widgetOff(s, off) === null)

/** The actions to choose from; the current one stays even if its plugin is off. */
export const offeredActions = (off: OffPlugins, current: ActionDef['type']) =>
  ACTION_TYPES.filter((a) => a.type === current || buttonOff(a, off) === null)

// ---------------------------------------------------------------- texts

/** What a downloaded plugin does right now. */
export function statusText(plugin: Plugin): string {
  switch (plugin.status) {
    case 'installing':
      return 'Installing…'
    case 'starting':
      return 'Starting…'
    case 'running':
      return 'Running'
    case 'failed':
      return 'Not working'
    case 'off':
      if (plugin.installed) return 'Off'
      return plugin.supported ? 'Not installed' : 'Not available on this computer'
  }
}
