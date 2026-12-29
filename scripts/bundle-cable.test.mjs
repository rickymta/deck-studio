import { createHash } from 'node:crypto'
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:http'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterAll, beforeAll, expect, it } from 'vitest'
import { differences, download } from './bundle-cable.mjs'

const sum = (text) => createHash('sha256').update(text).digest('hex')
let server, url, folder

beforeAll(async () => {
  server = createServer((request, response) => {
    if (request.url !== '/a.zip') response.statusCode = 503
    response.end('package')
  })
  await new Promise((done) => server.listen(0, '127.0.0.1', done))
  url = `http://127.0.0.1:${server.address().port}`
  folder = mkdtempSync(join(tmpdir(), 'cable-'))
})
afterAll(() => {
  server.close()
  rmSync(folder, { recursive: true })
})

it('takes only the package that was checked', async () => {
  expect(String(await download(`${url}/a.zip`, sum('package')))).toBe('package')
  await expect(download(`${url}/a.zip`, sum('other'))).rejects.toThrow('not the package')
  await expect(download(`${url}/gone.zip`, sum('package'))).rejects.toThrow('HTTP 503')
})

it('finds changed, missing and additional files', () => {
  const list = ['a', 'b', 'c'].map((name) => `${sum(name)}  ${name}\n`).join('')
  for (const name of ['a', 'b', 'c']) writeFileSync(join(folder, name), name)
  expect(differences(folder, list)).toEqual([])
  writeFileSync(join(folder, 'b'), 'changed')
  rmSync(join(folder, 'a'))
  writeFileSync(join(folder, 'evil.dll'), '')
  expect(differences(folder, list)).toEqual(['a', 'b', 'evil.dll'])
})
