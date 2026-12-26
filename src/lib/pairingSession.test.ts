import { invoke } from '@tauri-apps/api/core'
import { beforeEach, expect, it, vi } from 'vitest'
import { startPairing } from './pairingSession'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))

const answers: ((view: unknown) => void)[] = []
const cancelled = () => vi.mocked(invoke).mock.calls.filter(([c]) => c === 'cancel_pairing').length

beforeEach(() => {
  answers.length = 0
  vi.mocked(invoke).mockReset()
  vi.mocked(invoke).mockImplementation((cmd) =>
    cmd === 'start_pairing' ? new Promise((done) => answers.push(done)) : Promise.resolve(),
  )
})

it('cancels once, and only while the secret is valid', async () => {
  const session = startPairing()
  answers[0]({ uri: 'x' })
  expect(await session.view).toEqual({ uri: 'x' })
  session.cancel()
  session.cancel()
  expect(cancelled()).toBe(1)

  const used = startPairing()
  answers[1]({})
  await used.view
  used.used()
  used.cancel()
  expect(cancelled()).toBe(1)
})

it('cancels when the answer comes after the dialog was closed', async () => {
  const session = startPairing()
  session.cancel()
  expect(cancelled()).toBe(0)
  answers[0]({})
  expect(await session.view).toBeNull()
  expect(cancelled()).toBe(1)
})

it('leaves a newer session alone', async () => {
  const old = startPairing()
  old.cancel()
  const next = startPairing()
  answers[0]({})
  answers[1]({ uri: 'new' })
  expect(await old.view).toBeNull()
  expect(await next.view).toEqual({ uri: 'new' })
  expect(cancelled()).toBe(0)
})
