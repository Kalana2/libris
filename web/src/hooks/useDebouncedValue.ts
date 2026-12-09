import { useEffect, useState } from 'react'

/**
 * `value`, but only after it has stopped changing for `delay` ms. Used for
 * search: typing "dune" sends one request, not four.
 */
export function useDebouncedValue<T>(value: T, delay = 250): T {
  const [debounced, setDebounced] = useState(value)
  useEffect(() => {
    const timer = setTimeout(() => setDebounced(value), delay)
    // Runs before the next effect: a new keystroke cancels the pending update.
    return () => clearTimeout(timer)
  }, [value, delay])
  return debounced
}
