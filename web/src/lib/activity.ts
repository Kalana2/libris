// Turning audit-log events into short sentences for the dashboard.

/** What each action reads as after the actor: "alice lent …". */
const VERBS: Record<string, string> = {
  'book.added': 'added',
  'book.removed': 'removed',
  'book.lost': 'marked lost',
  'book.damaged': 'marked damaged',
  'book.repaired': 'repaired',
  'member.added': 'registered',
  'book.lent': 'lent',
  'book.returned': 'took back',
}

/** The verb for an action. An action this version does not know is shown as is. */
export function verb(action: string): string {
  return VERBS[action] ?? action
}

/**
 * How long ago `at` (an ISO time) was, from `now`: "just now", "5 min ago",
 * "3 h ago", "2 d ago". Times in the future (a clock slightly ahead) read
 * as "just now".
 */
export function timeAgo(at: string, now: Date): string {
  const seconds = Math.max(0, Math.round((now.getTime() - Date.parse(at)) / 1000))
  if (seconds < 60) return 'just now'
  const minutes = Math.floor(seconds / 60)
  if (minutes < 60) return `${minutes} min ago`
  const hours = Math.floor(minutes / 60)
  if (hours < 24) return `${hours} h ago`
  return `${Math.floor(hours / 24)} d ago`
}
