import { describe, expect, it } from 'vitest'
import { endpoints } from './serverInfo'

describe('endpoints', () => {
  it('lists host:port for each LAN address', () => {
    expect(
      endpoints({
        addresses: ['192.168.1.10', '10.0.0.5'],
        port: 8787,
        connected: 0,
        error: null,
        agentId: null,
        configDir: null,
      }),
    ).toEqual(['192.168.1.10:8787', '10.0.0.5:8787'])
  })

  it('is empty when the server failed to start', () => {
    expect(
      endpoints({
        addresses: ['192.168.1.10'],
        port: 8787,
        connected: 0,
        error: 'Port 8787 is already in use by another application',
        agentId: null,
        configDir: null,
      }),
    ).toEqual([])
  })
})
