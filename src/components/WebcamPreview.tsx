import { useEffect, useState } from 'react'
import { pluginCall, usePlugins } from '../lib/plugins'
import type { WebcamState } from '../lib/webcam'
import { followPreview } from '../lib/webcamPreview'

/** All that is in the preview window: what programs get from the camera of the phone. */
export default function WebcamPreview() {
  const { plugins } = usePlugins()
  const [picture, setPicture] = useState<string | null>(null)
  const state = plugins?.find((p) => p.id === 'webcam')?.state as WebcamState | null | undefined
  const name = state?.source?.name

  useEffect(() => {
    const stop = new AbortController()
    void followPreview((seen) => pluginCall('webcam', 'preview', { seen }), setPicture, stop.signal)
    return () => stop.abort()
  }, [])

  return (
    <main className="relative flex h-screen items-center justify-center overflow-hidden bg-black select-none">
      {picture ? (
        <img
          src={picture}
          alt="What the camera of the phone sees"
          draggable={false}
          className="h-full w-full object-contain"
        />
      ) : (
        <p role="status" className="px-4 text-center text-sm text-muted">
          Waiting for the picture
        </p>
      )}
      {name && (
        <p className="absolute bottom-2 left-2 max-w-[calc(100%-1rem)] truncate rounded-md bg-black/60 px-2 py-0.5 text-xs">
          {name}
        </p>
      )}
    </main>
  )
}
