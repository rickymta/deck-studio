import { invoke } from '@tauri-apps/api/core'
import { useEffect, useState } from 'react'
import { endpoints, type ServerInfo } from './lib/serverInfo'

const POLL_MS = 2000

export default function App() {
  const [info, setInfo] = useState<ServerInfo | null>(null)
  const [failure, setFailure] = useState<string | null>(null)

  useEffect(() => {
    let active = true
    const poll = () => {
      invoke<ServerInfo>('server_info')
        .then((next) => {
          if (!active) return
          setInfo(next)
          setFailure(null)
        })
        .catch((e: unknown) => {
          if (active) setFailure(String(e))
        })
    }
    poll()
    const timer = setInterval(poll, POLL_MS)
    return () => {
      active = false
      clearInterval(timer)
    }
  }, [])

  const error = info?.error ?? failure
  const list = info ? endpoints(info) : []
  const connected = info?.connected ?? 0

  return (
    <main className="min-h-screen bg-zinc-900 p-8 text-zinc-100">
      <h1 className="text-2xl font-semibold">DeckStudio</h1>
      {error && (
        <div
          role="alert"
          className="mt-6 rounded-lg border border-red-500 bg-red-950 p-4 text-red-200"
        >
          {error}
        </div>
      )}
      <section className="mt-6">
        <h2 className="text-sm uppercase tracking-wide text-zinc-400">
          Enter one of these addresses on your phone
        </h2>
        {list.length > 0 ? (
          <ul className="mt-2 space-y-1 font-mono text-xl">
            {list.map((endpoint) => (
              <li key={endpoint}>{endpoint}</li>
            ))}
          </ul>
        ) : (
          !error && <p className="mt-2 text-zinc-400">No network address found.</p>
        )}
      </section>
      <p className="mt-8 text-lg">
        {connected} {connected === 1 ? 'device' : 'devices'}
      </p>
    </main>
  )
}
