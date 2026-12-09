// Adds DOM matchers such as `toBeInTheDocument()` and `toHaveClass()`.
import '@testing-library/jest-dom/vitest'

import { cleanup } from '@testing-library/react'
import { afterEach } from 'vitest'

// jsdom has no layout engine, so two browser APIs that cmdk (the ⌘K menu)
// uses are missing. Real browsers have both; tests only need them to exist.
Element.prototype.scrollIntoView ??= () => {}
globalThis.ResizeObserver ??= class {
  observe() {}
  unobserve() {}
  disconnect() {}
}

// Remove whatever a test rendered, so the next test starts with an empty page.
// (Testing Library only does this by itself when Vitest globals are enabled.)
afterEach(() => {
  cleanup()
})
