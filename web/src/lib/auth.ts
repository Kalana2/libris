// Helpers for signing in that are plain functions, so they are easy to test.

/**
 * Where to go after signing in: the `next` page from the URL, but only if it
 * is a path inside this app. Anything else goes to the dashboard.
 *
 * Without the check, a link such as `/login?next=https://evil.example` would
 * send a librarian straight from our real sign-in page to a fake one (an
 * "open redirect"). `//evil.example` and `/\evil.example` are caught too:
 * browsers read both as "another website".
 */
export function safeNext(next: string | null): string {
  if (!next || !next.startsWith('/')) return '/'
  if (next.startsWith('//') || next.startsWith('/\\')) return '/'
  return next
}

/** `/login?next=...` for the page the visitor wanted. */
export function loginPath(wanted: string): string {
  return wanted === '/' ? '/login' : `/login?next=${encodeURIComponent(wanted)}`
}
