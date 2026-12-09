import { type RefObject, useEffect, useRef, useState } from 'react'

/**
 * Behaviour shared by the drawer and the dialog: Escape closes it, focus
 * moves into it when it opens, and goes back to where it was when it closes
 * (so keyboard users don't lose their place).
 */
export function useOverlay(panel: RefObject<HTMLElement | null>, onClose: () => void) {
  // The element that had focus before the overlay opened. Read during the
  // first render, before React's `autoFocus` moves focus into the panel.
  const [opener] = useState(() => document.activeElement as HTMLElement | null)

  // Keep the latest `onClose` without re-running the effect: callers may pass
  // a new arrow function on every render, and re-running would steal focus.
  const close = useRef(onClose)
  useEffect(() => {
    close.current = onClose
  })

  useEffect(() => {
    // A field with `autoFocus` already has focus; otherwise focus the panel
    // itself, so screen readers announce the dialog without a button lighting up.
    if (!panel.current?.contains(document.activeElement)) panel.current?.focus()

    function onKey(event: KeyboardEvent) {
      if (event.key === 'Escape') close.current()
    }
    document.addEventListener('keydown', onKey)
    return () => {
      document.removeEventListener('keydown', onKey)
      opener?.focus()
    }
  }, [panel, opener])
}
