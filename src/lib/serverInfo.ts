export interface ServerInfo {
  addresses: string[]
  port: number
  connected: number
  error: string | null
  agentId: string | null
}

/** `host:port` for each LAN address; empty when the server failed to start. */
export function endpoints(info: ServerInfo): string[] {
  if (info.error !== null) return []
  return info.addresses.map((address) => `${address}:${info.port}`)
}
