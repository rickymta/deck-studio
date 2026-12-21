import { invoke } from '@tauri-apps/api/core'
import { useCallback, useEffect, useState } from 'react'
import {
  placeLabel,
  toSavedPlace,
  weatherLabel,
  type PlaceView,
  type SavedPlace,
  type WeatherMessage,
} from '../lib/dashboard'
import { useDashboardChanged } from '../lib/useDashboardChanged'
import Alert from './Alert'

const KINDS: ['place', 'weather'] = ['place', 'weather']
const DEBOUNCE_MS = 400
const MAX_RESULTS = 5

export default function PlacePicker() {
  const [place, setPlace] = useState<SavedPlace | null>(null)
  const [weather, setWeather] = useState<WeatherMessage | null>(null)
  const [query, setQuery] = useState('')
  const [results, setResults] = useState<PlaceView[]>([])
  const [failure, setFailure] = useState<string | null>(null)
  const [loadError, setLoadError] = useState<string | null>(null)
  const [liveError, setLiveError] = useState<string | null>(null)

  const load = useCallback(() => {
    Promise.all([
      invoke<SavedPlace | null>('get_place'),
      invoke<WeatherMessage | null>('weather_now'),
    ])
      .then(([p, w]) => {
        setPlace(p)
        setWeather(w)
        setLoadError(null)
      })
      .catch((e: unknown) => setLoadError(String(e)))
  }, [])
  useDashboardChanged(KINDS, load, setLiveError)

  useEffect(() => {
    const q = query.trim()
    if (q === '') return
    let active = true
    const timer = setTimeout(() => {
      invoke<PlaceView[]>('search_places', { query: q, language: navigator.language })
        .then((found) => {
          if (!active) return
          setResults(found.slice(0, MAX_RESULTS))
          setFailure(null)
        })
        .catch((e: unknown) => {
          if (active) setFailure(String(e))
        })
    }, DEBOUNCE_MS)
    return () => {
      active = false
      clearTimeout(timer)
    }
  }, [query])

  const choose = (p: PlaceView) => {
    invoke('set_place', { place: toSavedPlace(p) })
      .then(() => {
        setQuery('')
        setResults([])
        setFailure(null)
        load()
      })
      .catch((e: unknown) => {
        setFailure(String(e))
        load()
      })
  }

  const clear = () => {
    invoke('set_place', { place: null })
      .then(() => {
        setFailure(null)
        load()
      })
      .catch((e: unknown) => {
        setFailure(String(e))
        load()
      })
  }

  const shown = query.trim() === '' ? [] : results

  return (
    <section className="mt-8">
      <h2 className="text-sm uppercase tracking-wide text-zinc-400">Weather city</h2>
      <Alert message={failure} />
      <Alert message={loadError} />
      <Alert message={liveError} />
      {place ? (
        <div className="mt-2 flex items-center gap-3">
          <div className="flex-1">
            <p>{placeLabel(place)}</p>
            {weather ? (
              <p className="text-sm text-zinc-400">
                {Math.round(weather.current.tempC)}°C · {weatherLabel(weather.current.code)} ·{' '}
                {Math.round(weather.current.windKmh)} km/h
              </p>
            ) : (
              <p className="text-sm text-zinc-400">Weather not loaded yet.</p>
            )}
          </div>
          <button
            type="button"
            onClick={clear}
            className="rounded border border-zinc-600 px-3 py-1 text-sm hover:bg-zinc-800"
          >
            Clear
          </button>
        </div>
      ) : (
        <p className="mt-2 text-zinc-400">No city selected.</p>
      )}
      <input
        type="search"
        aria-label="Search city"
        placeholder="Search city…"
        value={query}
        onChange={(e) => {
          setQuery(e.target.value)
          setResults([])
        }}
        className="mt-3 w-full rounded border border-zinc-700 bg-zinc-800 px-3 py-2 text-zinc-100 placeholder:text-zinc-500"
      />
      {shown.length > 0 && (
        <ul className="mt-2 divide-y divide-zinc-800 rounded border border-zinc-800">
          {shown.map((p) => (
            <li key={`${p.lat},${p.lon}`}>
              <button
                type="button"
                onClick={() => choose(p)}
                className="w-full px-3 py-2 text-left hover:bg-zinc-800"
              >
                {placeLabel(p)}
              </button>
            </li>
          ))}
        </ul>
      )}
    </section>
  )
}
