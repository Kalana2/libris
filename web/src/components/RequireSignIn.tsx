import type { ReactNode } from 'react'
import { Navigate, useLocation } from 'react-router'

import { useMe } from '../hooks/queries'
import { loginPath } from '../lib/auth'

/**
 * Shows its children only to a signed-in librarian; anyone else goes to the
 * sign-in page, which brings them back here afterwards.
 *
 * This is a convenience, not the protection: the server refuses every
 * library request without a session anyway (Lesson 36). The guard only
 * spares the visitor a screen full of 401 errors.
 */
export function RequireSignIn({ children }: { children: ReactNode }) {
  const me = useMe()
  const location = useLocation()

  // Asking the server who we are: show the empty background, not a flash of
  // the app or of the sign-in page.
  if (me.isPending) return <div aria-busy="true" className="h-screen bg-app" />

  if (me.data === null) {
    return <Navigate to={loginPath(location.pathname + location.search)} replace />
  }
  // Signed in, or the server is unreachable: show the app, whose banner
  // explains an unreachable server better than a sign-in form could.
  return children
}
