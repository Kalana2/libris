import { render, screen } from '@testing-library/react'
import { describe, expect, it } from 'vitest'

import { type BadgeStatus, StatusBadge } from './StatusBadge'

describe('StatusBadge', () => {
  it('shows a readable label for every status', () => {
    const cases: [BadgeStatus, string][] = [
      ['available', 'Available'],
      ['borrowed', 'Borrowed'],
      ['overdue', 'Overdue'],
      ['damaged', 'Damaged'],
      ['lost', 'Lost'],
      ['returned', 'Returned'],
    ]
    for (const [status, label] of cases) {
      const { unmount } = render(<StatusBadge status={status} />)
      expect(screen.getByText(label)).toBeInTheDocument()
      unmount()
    }
  })

  it('uses the tone tokens, not raw colors', () => {
    render(<StatusBadge status="damaged" />)
    expect(screen.getByText('Damaged')).toHaveClass('bg-warning-bg', 'text-warning')
  })
})
