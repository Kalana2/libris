import { describe, expect, it } from 'vitest'

import { timeAgo, verb } from './activity'

describe('verb', () => {
  it('reads each known action as a verb', () => {
    expect(verb('book.lent')).toBe('lent')
    expect(verb('book.lost')).toBe('marked lost')
    expect(verb('member.added')).toBe('registered')
  })

  it('shows an unknown action as it is', () => {
    expect(verb('book.teleported')).toBe('book.teleported')
  })
})

describe('timeAgo', () => {
  const now = new Date('2026-12-12T12:00:00Z')

  it('rounds to the largest whole unit', () => {
    expect(timeAgo('2026-12-12T11:59:30Z', now)).toBe('just now')
    expect(timeAgo('2026-12-12T11:55:00Z', now)).toBe('5 min ago')
    expect(timeAgo('2026-12-12T09:00:00Z', now)).toBe('3 h ago')
    expect(timeAgo('2026-12-10T12:00:00Z', now)).toBe('2 d ago')
  })

  it('treats a time slightly in the future as now', () => {
    expect(timeAgo('2026-12-12T12:00:05Z', now)).toBe('just now')
  })
})
