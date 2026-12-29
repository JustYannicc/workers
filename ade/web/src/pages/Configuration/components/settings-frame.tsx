import { createContext, useContext } from 'react'
import type { SettingsPageId } from '../lib/settings-pages'

/** Which page is open: a section on another page draws nothing. */
export const SettingsPageContext = createContext<SettingsPageId | null>(null)

/** Close settings; the page header draws the button. */
export const SettingsCloseContext = createContext<(() => void) | undefined>(
  undefined,
)

export const useSettingsPageId = () => useContext(SettingsPageContext)
export const useSettingsClose = () => useContext(SettingsCloseContext)
