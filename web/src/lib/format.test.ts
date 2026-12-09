import { describe, expect, it } from 'vitest'

import { formatDate } from './format'

describe('formatDate', () => {
  it('prints API dates as short English dates', () => {
    expect(formatDate('2026-01-15')).toBe('Jan 15, 2026')
    expect(formatDate('2025-12-31')).toBe('Dec 31, 2025')
  })
})
