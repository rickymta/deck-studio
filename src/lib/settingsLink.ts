import { createContext, useContext } from 'react'

/** A feature whose settings another page can open. */
export type SettingsTarget = 'obs' | 'weather'

/** Opens the settings page at a feature. */
export const OpenSettings = createContext<(target: SettingsTarget) => void>(() => {})
export const useOpenSettings = () => useContext(OpenSettings)
