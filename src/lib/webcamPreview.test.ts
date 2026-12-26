import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { followPreview, type PreviewAnswer } from './webcamPreview'

beforeEach(() => {
  vi.useFakeTimers()
})
afterEach(() => {
  vi.useRealTimers()
})

test('asks for one picture at a time, at most 15 per second', async () => {
  const stop = new AbortController()
  let number = 0
  let open = 0
  const seen: (number | null)[] = []
  const ask = async (last: number | null): Promise<PreviewAnswer> => {
    seen.push(last)
    expect(++open).toBe(1)
    await new Promise((done) => setTimeout(done, 10))
    open--
    return { number: ++number, image: 'x' }
  }
  const show = vi.fn()
  void followPreview(ask, show, stop.signal)
  await vi.advanceTimersByTimeAsync(1000)
  stop.abort()
  expect(seen.slice(0, 3)).toEqual([null, 1, 2])
  expect(seen.length).toBeGreaterThan(12)
  expect(seen.length).toBeLessThanOrEqual(16)
  expect(show).toHaveBeenCalledWith('data:image/jpeg;base64,x')
  const calls = seen.length
  await vi.advanceTimersByTimeAsync(5000)
  expect(seen.length).toBe(calls)
})

test('keeps the picture when nothing is new, and takes it away when there is none', async () => {
  const stop = new AbortController()
  const answers: PreviewAnswer[] = [{ number: 4, image: 'a' }, null, { number: 5, image: null }]
  const asked: (number | null)[] = []
  const show = vi.fn()
  const ask = (seen: number | null) => {
    asked.push(seen)
    return Promise.resolve(answers.shift() ?? null)
  }
  void followPreview(ask, show, stop.signal)
  await vi.advanceTimersByTimeAsync(400)
  stop.abort()
  expect(show.mock.calls).toEqual([['data:image/jpeg;base64,a'], [null]])
  expect(asked.slice(0, 4)).toEqual([null, 4, 4, 5])
})

test('goes on after the plugin failed', async () => {
  const stop = new AbortController()
  const show = vi.fn()
  const ask = vi
    .fn<(seen: number | null) => Promise<PreviewAnswer>>()
    .mockResolvedValueOnce({ number: 9, image: 'a' })
    .mockRejectedValueOnce('Webcam is not running')
    .mockResolvedValue({ number: 1, image: 'b' })
  void followPreview(ask, show, stop.signal)
  await vi.advanceTimersByTimeAsync(500)
  expect(show).toHaveBeenLastCalledWith(null)
  expect(ask).toHaveBeenCalledTimes(2)
  await vi.advanceTimersByTimeAsync(1000)
  stop.abort()
  // Another run of the plugin counts from the start.
  expect(ask.mock.calls[2]).toEqual([null])
  expect(show).toHaveBeenLastCalledWith('data:image/jpeg;base64,b')
})
