/// <reference types="vite/client" />
import { describe, expect, it, vi } from 'vitest'
import type { Todo } from './dashboard'
import { validateDeck, type DeckConfig } from './deck'
import { createDemo } from './demo'
import type { DeviceView } from './pairing'
import type { Plugin } from './plugins'

interface WebcamState {
  settings: object
}

const sources = import.meta.glob<string>(['../**/*.{ts,tsx}', '!../**/*.test.ts', '!./demo.ts'], {
  query: '?raw',
  import: 'default',
  eager: true,
})

/** Every command name passed to `invoke` in the UI, plus those behind the Tauri packages we call. */
function usedCommands(): string[] {
  const names = Object.values(sources).flatMap((text) =>
    [...text.matchAll(/\binvoke(?:<[^(]*>)?\(\s*'([^']+)'/g)].map((m) => m[1]),
  )
  return [
    ...new Set(names),
    ...['get_panel', 'save_screen', 'widget_catalog', 'panel_templates', 'preview_data'],
    ...['plugin:autostart|is_enabled', 'plugin:autostart|enable', 'plugin:autostart|disable'],
    ...['plugin:app|version', 'plugin:dialog|open'],
  ]
}

/** What the command answers or throws, as text when it throws. */
function outcome(call: () => unknown): unknown {
  try {
    return call()
  } catch (e) {
    return String(e)
  }
}

describe('demo', () => {
  it('knows every command the UI calls', () => {
    const commands = usedCommands()
    expect(commands.length).toBeGreaterThan(35)
    const args = { todo: {}, ids: [], query: 'ha', deck: {}, panel: {} }
    for (const cmd of commands) {
      expect(outcome(() => createDemo(vi.fn())(cmd, args))).not.toBe(`demo: unknown command ${cmd}`)
    }
  })

  it('rejects an unknown command by name', () => {
    expect(() => createDemo(vi.fn())('nope')).toThrow('demo: unknown command nope')
  })

  it('rejects what needs the real computer', () => {
    const demo = createDemo(vi.fn())
    expect(() => demo('import_icon')).toThrow('Not available in demo')
  })

  it('starts in the state that the address asks for', () => {
    const demo = createDemo(vi.fn(), { webcam: 'failed', cable: 'none', phones: 'none' })
    const plugin = (id: string) => (demo('plugins') as Plugin[]).find((p) => p.id === id)!
    expect(plugin('webcam')).toMatchObject({ installed: true, status: 'failed' })
    expect(plugin('microphone')).toMatchObject({ status: 'running', state: { output: null } })
    expect(demo('list_devices')).toEqual([])
  })

  it('installs, turns off and removes the webcam', () => {
    const emit = vi.fn()
    const demo = createDemo(emit)
    const webcam = () => (demo('plugins') as Plugin[]).find((p) => p.id === 'webcam')!
    const call = (method: string, params: object) =>
      demo('plugin_call', { id: 'webcam', method, params })
    expect(webcam()).toMatchObject({ installed: false, enabled: false, status: 'off' })
    expect(() => call('stop', {})).toThrow('not running')
    demo('install_plugin', { id: 'webcam' })
    expect(emit).toHaveBeenCalledWith('plugins-changed', null)
    expect(webcam()).toMatchObject({ installed: true, enabled: true, status: 'running' })

    call('start', { deviceId: 'demo-phone-1' })
    expect(webcam().state).toMatchObject({ source: { deviceId: 'demo-phone-1', name: 'Pixel 8' } })
    call('settings', { ...(webcam().state as WebcamState).settings, mirror: true })
    expect(webcam().state).toMatchObject({ settings: { mirror: true } })
    call('stop', {})
    expect(webcam().state).toMatchObject({ source: null })

    demo('enable_plugin', { id: 'webcam', on: false })
    expect(webcam()).toMatchObject({ installed: true, enabled: false, status: 'off', state: null })
    demo('uninstall_plugin', { id: 'webcam' })
    expect(webcam()).toMatchObject({ installed: false, enabled: false })
  })

  it('runs the microphone', () => {
    const demo = createDemo(vi.fn())
    const state = () => (demo('plugins') as Plugin[]).find((p) => p.id === 'microphone')!.state
    const call = (method: string, params: object) =>
      demo('plugin_call', { id: 'microphone', method, params })
    demo('install_plugin', { id: 'microphone' })
    expect(state()).toMatchObject({ output: { virtual: true }, source: null, level: 0 })

    call('start', { deviceId: 'demo-phone-1' })
    expect(state()).toMatchObject({ source: { deviceId: 'demo-phone-1', name: 'Pixel 8' } })
    expect((state() as { level: number }).level).toBeGreaterThan(0)
    call('settings', { output: 'speakers', gain: 150, muted: true, noiseSuppression: false })
    expect(state()).toMatchObject({ output: { id: 'speakers' }, settings: { gain: 150 } })
    call('settings', { output: null, gain: 100, muted: false, noiseSuppression: true })
    expect(state()).toMatchObject({ output: { virtual: true } })
    call('stop', {})
    expect(state()).toMatchObject({ source: null, level: 0 })
  })

  it('turns a part of the app off and on', () => {
    const demo = createDemo(vi.fn())
    const obs = () => (demo('plugins') as Plugin[]).find((p) => p.id === 'obs')!
    expect(obs()).toMatchObject({ builtIn: true, enabled: true, status: 'running' })
    demo('enable_plugin', { id: 'obs', on: false })
    expect(obs()).toMatchObject({ enabled: false, status: 'off' })
    expect(demo('obs_status')).toMatchObject({ state: 'disabled' })
  })

  it('has a deck that passes validation', () => {
    expect(validateDeck(createDemo(vi.fn())('get_deck') as DeckConfig)).toEqual([])
  })

  it('keeps saved pages and decks, detached from the caller', () => {
    const emit = vi.fn()
    const demo = createDemo(emit)
    const panel = { version: 1, pages: [{ id: 'x', name: 'X' }] }
    const deck = demo('get_deck') as DeckConfig
    demo('save_screen', { panel, deck })
    expect(emit).not.toHaveBeenCalled()
    panel.pages[0].name = 'changed later'
    expect(demo('get_panel')).toEqual({ version: 1, pages: [{ id: 'x', name: 'X' }] })
    deck.pages[0].name = 'Renamed'
    expect((demo('get_deck') as DeckConfig).pages[0].name).not.toBe('Renamed')
    demo('save_screen', { panel, deck })
    expect((demo('get_deck') as DeckConfig).pages[0].name).toBe('Renamed')
    expect(emit).toHaveBeenCalledWith('deck-changed', null)
  })

  it('adds, edits, ticks, reorders and removes to-dos', () => {
    const demo = createDemo(vi.fn())
    const list = () => demo('list_todos') as Todo[]
    expect(list()).toHaveLength(3)
    const added = demo('add_todo', { title: 'New', note: '', due: null, dueTime: null }) as Todo
    demo('update_todo', { id: added.id, title: 'Newer', note: 'n', due: null, dueTime: null })
    demo('set_todo_done', { id: added.id, done: true })
    expect(list().find((t) => t.id === added.id)).toMatchObject({ title: 'Newer', done: true })
    const ids = list().map((t) => t.id)
    demo('reorder_todos', { ids: [...ids].reverse() })
    expect(list().find((t) => t.id === ids[0])?.order).toBe(3)
    demo('remove_todo', { id: added.id })
    expect(list()).toHaveLength(3)
    expect(() => demo('remove_todo', { id: added.id })).toThrow()
  })

  it('counts only connected phones and forgets a revoked one', () => {
    const emit = vi.fn()
    const demo = createDemo(emit)
    const connected = () => (demo('server_info') as { connected: number }).connected
    const phone = (demo('list_devices') as DeviceView[]).find((d) => d.connected)!
    expect(connected()).toBe(1)
    demo('revoke_device', { deviceId: phone.deviceId })
    expect(connected()).toBe(0)
    expect(emit).toHaveBeenCalledWith('devices-changed', {
      kind: 'revoked',
      deviceId: phone.deviceId,
    })
  })
})
