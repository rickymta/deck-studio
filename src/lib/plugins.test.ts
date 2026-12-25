import { describe, expect, it } from 'vitest'
import { ACTION_TYPES, type ActionDef } from './deck'
import type { WidgetSpec } from './panel'
import {
  actionPlugin,
  offPlugins,
  offeredActions,
  offeredSpecs,
  statusText,
  visibleSections,
  type Plugin,
} from './plugins'

const builtIn = (id: string, name: string, enabled = true): Plugin => ({
  id,
  name,
  description: '',
  builtIn: true,
  supported: true,
  installed: true,
  enabled,
  status: enabled ? 'running' : 'off',
  error: null,
  state: null,
})
const webcam = (patch: Partial<Plugin>): Plugin => ({
  ...builtIn('webcam', 'Webcam'),
  builtIn: false,
  ...patch,
})
const microphone = (patch: Partial<Plugin>): Plugin => ({
  ...builtIn('microphone', 'Microphone'),
  builtIn: false,
  ...patch,
})
const labels = (plugins: Plugin[] | null) => visibleSections(plugins).map((s) => s.label)

describe('sections', () => {
  it('are all there until the plugins are known', () => {
    expect(labels(null)).toEqual([
      'Pages',
      'Buttons',
      'Planner',
      'Devices',
      'Phone audio',
      'Plugins',
      'General',
    ])
  })

  it('go away with their plugin', () => {
    const plugins = [
      builtIn('phone-audio', 'Phone audio', false),
      builtIn('planner', 'Planner', false),
      builtIn('weather', 'Weather', false),
    ]
    expect(labels(plugins)).toEqual(['Pages', 'Buttons', 'Devices', 'Plugins', 'General'])
  })

  it('keep the weather city reachable without the planner', () => {
    const plugins = [builtIn('planner', 'Planner', false), builtIn('weather', 'Weather')]
    const section = visibleSections(plugins).find((s) => s.id === 'planner')
    expect(section?.label).toBe('Weather')
    expect(section?.description).not.toMatch(/to-do/)
  })

  it.each([
    ['Webcam', webcam],
    ['Microphone', microphone],
  ])('show %s while it runs or comes back, not when it is off or has given up', (name, plugin) => {
    const shown = (patch: Partial<Plugin>) => labels([plugin(patch)]).includes(name)
    expect(shown({ status: 'running' })).toBe(true)
    expect(shown({ status: 'starting' })).toBe(true)
    expect(shown({ status: 'off', enabled: false })).toBe(false)
    expect(shown({ status: 'installing' })).toBe(false)
    expect(shown({ status: 'failed' })).toBe(false)
    expect(labels(null)).not.toContain(name)
  })

  it('show the webcam and the microphone apart from each other', () => {
    const off = { enabled: false, status: 'off' } as const
    expect(labels([webcam({}), microphone(off)])).not.toContain('Microphone')
    expect(labels([webcam(off), microphone({})])).not.toContain('Webcam')
  })
})

describe('what belongs to a plugin that is off', () => {
  const spec = (type: WidgetSpec['type'], plugin: string | null): WidgetSpec => ({
    ...{ type, plugin, name: type, group: '', description: '' },
    ...{ w: 1, h: 1, minW: 1, minH: 1 },
  })
  const off = offPlugins([
    builtIn('hardware', 'Hardware monitor', false),
    builtIn('obs', 'OBS'),
    webcam({ enabled: false, status: 'off' }),
  ])

  it('is found by name, and only for the parts of the app', () => {
    expect([...off]).toEqual([['hardware', 'Hardware monitor']])
    expect(offPlugins(null).size).toBe(0)
  })

  it('is not offered in the catalog', () => {
    const specs = [spec('clock', null), spec('chart', 'hardware')]
    expect(offeredSpecs(specs, off).map((s) => s.type)).toEqual(['clock'])
  })

  it('is not offered as an action, unless the button has it already', () => {
    const types = (current: ActionDef['type']) => offeredActions(off, current).map((a) => a.type)
    expect(types('hotkey')).not.toContain('monitor')
    expect(types('hotkey')).toContain('obs')
    expect(types('monitor')).toHaveLength(ACTION_TYPES.length)
  })

  it('knows the plugin of an action', () => {
    expect(actionPlugin('obs')).toBe('obs')
    expect(actionPlugin('monitor')).toBe('hardware')
    expect(actionPlugin('media')).toBeNull()
  })
})

describe('statusText', () => {
  it('says what a downloaded plugin does', () => {
    expect(statusText(webcam({ installed: false, enabled: false, status: 'off' }))).toBe(
      'Not installed',
    )
    expect(statusText(webcam({ status: 'installing' }))).toBe('Installing…')
    expect(statusText(webcam({ status: 'starting' }))).toBe('Starting…')
    expect(statusText(webcam({ status: 'running' }))).toBe('Running')
    expect(statusText(webcam({ status: 'failed' }))).toBe('Not working')
    expect(statusText(webcam({ enabled: false, status: 'off' }))).toBe('Off')
  })

  it('says why a plugin cannot be installed', () => {
    const plugin = webcam({ supported: false, installed: false, enabled: false, status: 'off' })
    expect(statusText(plugin)).toBe('Not available on this computer')
  })
})
