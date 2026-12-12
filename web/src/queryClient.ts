// The one QueryClient setup, shared by the app (main.tsx) and the tests
// (test/render.tsx), so the tests exercise the same 401 handling.

import { MutationCache, QueryCache, QueryClient } from '@tanstack/react-query'

import { ApiError } from './api/client'
import { keys } from './hooks/queries'

/** True for the server's "no valid session" answer. */
export function isSignedOut(error: unknown): boolean {
  return error instanceof ApiError && error.status === 401 && error.code === 'unauthenticated'
}

/**
 * Any request answered `401 unauthenticated` (the session expired, or was
 * ended elsewhere) marks the browser as signed out. `RequireSignIn` then
 * sends it to the sign-in page. One place, instead of a check in every page.
 *
 * A wrong password is also a 401, but with the code `invalid_credentials`,
 * so a failed sign-in does not count as signing out.
 */
export function createQueryClient({ retry = true }: { retry?: boolean } = {}) {
  const signOutOn401 = (error: unknown) => {
    if (isSignedOut(error)) client.setQueryData(keys.me, null)
  }
  const client: QueryClient = new QueryClient({
    queryCache: new QueryCache({ onError: signOutOn401 }),
    mutationCache: new MutationCache({ onError: signOutOn401 }),
    defaultOptions: {
      queries: {
        // Library data changes rarely; don't refetch every time the tab regains focus.
        staleTime: 30_000,
        refetchOnWindowFocus: false,
        // Retrying a 401 cannot help; retry other failures as TanStack does by default.
        retry: retry ? (count, error) => !isSignedOut(error) && count < 3 : false,
      },
    },
  })
  return client
}
