import { createContext, useContext } from 'react'

export type Theme = 'light' | 'dark'

export interface ThemeState {
  theme: Theme
  toggle: () => void
}

/**
 * One theme for the whole app. A context (rather than state inside one
 * component) lets the sidebar button and the ⌘K palette share it.
 */
export const ThemeContext = createContext<ThemeState | null>(null)

/** The current theme and a toggle, from the nearest `<ThemeProvider>`. */
export function useTheme(): ThemeState {
  const state = useContext(ThemeContext)
  if (!state) throw new Error('useTheme must be used inside <ThemeProvider>')
  return state
}
