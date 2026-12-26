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
  const all = ['Pages', 'Buttons', 'Phones', 'To-dos', 'Settings']

  it('are all there until the plugins are known', () => {
    expect(labels(null)).toEqual(all)
  })

  it.each([true, false])('lose the to-dos with the planner (weather on: %s)', (weather) => {
    const plugins = [builtIn('planner', 'Planner', false), builtIn('weather', 'Weather', weather)]
    expect(labels(plugins)).toEqual(['Pages', 'Buttons', 'Phones', 'Settings'])
  })

  it('do not follow the other plugins', () => {
    const off = { installed: false, enabled: false, status: 'off' } as const
    expect(labels([webcam({}), microphone({})])).toEqual(all)
    expect(labels([webcam(off), microphone(off), builtIn('phone-audio', 'Audio', false)])).toEqual(
      all,
    )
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
