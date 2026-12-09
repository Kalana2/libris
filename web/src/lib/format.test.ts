import { describe, expect, it } from 'vitest'

import { daysBetween, formatDate, todayIso } from './format'

describe('formatDate', () => {
  it('prints API dates as short English dates', () => {
    expect(formatDate('2026-01-15')).toBe('Jan 15, 2026')
    expect(formatDate('2025-12-31')).toBe('Dec 31, 2025')
  })
})

describe('todayIso and daysBetween', () => {
  it('formats a local date like the API does', () => {
    expect(todayIso(new Date(2026, 0, 5))).toBe('2026-01-05')
  })

  it('counts whole days, also across months', () => {
    expect(daysBetween('2026-01-01', '2026-01-15')).toBe(14)
    expect(daysBetween('2026-01-30', '2026-02-02')).toBe(3)
    expect(daysBetween('2026-01-15', '2026-01-15')).toBe(0)
  })
})
