import { invoke } from '@tauri-apps/api/core'
import { useCallback, useState } from 'react'
import { placeLabel, type SavedPlace } from '../lib/dashboard'
import { useOpenSettings } from '../lib/settingsLink'
import { useDashboardChanged } from '../lib/useDashboardChanged'
import Alert from './Alert'
import Button from './ui/Button'

const KINDS: ['place'] = ['place']

/** The city of every weather widget, with the way to change it. */
export default function WeatherCity() {
  /** Undefined until it is known. */
  const [place, setPlace] = useState<SavedPlace | null | undefined>(undefined)
  const [failure, setFailure] = useState<string | null>(null)
  const openSettings = useOpenSettings()

  const load = useCallback(() => {
    invoke<SavedPlace | null>('get_place')
      .then((next) => {
        setPlace(next)
        setFailure(null)
      })
      .catch((e: unknown) => setFailure(String(e)))
  }, [])
  useDashboardChanged(KINDS, load, setFailure)

  return (
    <>
      <div className="flex items-center gap-3">
        <p className="min-w-0 flex-1 text-sm">
          {place ? placeLabel(place) : place === null && 'No city selected.'}
        </p>
        <Button onClick={() => openSettings('weather')}>
          {place === null ? 'Choose' : 'Change'}
        </Button>
      </div>
      <Alert message={failure} />
    </>
  )
}
