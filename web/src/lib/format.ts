const DATE = new Intl.DateTimeFormat('en', {
  month: 'short',
  day: 'numeric',
  year: 'numeric',
  timeZone: 'UTC',
})

/**
 * "2026-01-15" → "Jan 15, 2026". The API sends plain calendar dates, so the
 * date is read and printed in UTC: no time zone can shift it by a day.
 */
export function formatDate(iso: string): string {
  return DATE.format(new Date(`${iso}T00:00:00Z`))
}
