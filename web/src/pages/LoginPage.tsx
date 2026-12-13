import { BookOpen, LogIn } from 'lucide-react'
import { type FormEvent, useState } from 'react'
import { Navigate, useNavigate, useSearchParams } from 'react-router'

import { ApiError } from '../api/client'
import { Button } from '../components/Button'
import { Callout } from '../components/Callout'
import { Field } from '../components/Field'
import { ThemeProvider } from '../components/ThemeProvider'
import { useLogin } from '../hooks/mutations'
import { useMe } from '../hooks/queries'
import { safeNext } from '../lib/auth'

/** What to tell the visitor when signing in fails. */
function failure(error: unknown): string {
  if (error instanceof ApiError && error.code === 'invalid_credentials') {
    // The server does not say which part was wrong, and neither do we.
    return 'Wrong username or password.'
  }
  if (error instanceof ApiError && error.code === 'network_error') return error.message
  return error instanceof Error ? error.message : String(error)
}

/** The sign-in page: outside the app shell, shown to signed-out visitors. */
export function LoginPage() {
  const me = useMe()
  const login = useLogin()
  const navigate = useNavigate()
  const [params] = useSearchParams()
  const next = safeNext(params.get('next'))
  const [form, setForm] = useState({ username: '', password: '' })
  const [error, setError] = useState<string | null>(null)

  // Already signed in (say, the page was bookmarked): go straight on.
  if (me.data) return <Navigate to={next} replace />

  async function submit(event: FormEvent) {
    event.preventDefault()
    setError(null)
    try {
      await login.mutateAsync(form)
      navigate(next, { replace: true })
    } catch (e) {
      setError(failure(e))
      // Keep the name, clear the password: the usual sign-in behaviour.
      setForm((f) => ({ ...f, password: '' }))
    }
  }

  return (
    <ThemeProvider>
      <main className="grid min-h-screen place-items-center bg-app px-4">
        <form
          onSubmit={submit}
          aria-labelledby="login-title"
          className="flex w-full max-w-sm flex-col gap-5 rounded-xl border border-line bg-surface p-6 shadow-xs"
        >
          <div className="flex flex-col items-center gap-3 text-center">
            <span className="grid size-9 place-items-center rounded-lg bg-primary text-on-primary">
              <BookOpen size={18} aria-hidden />
            </span>
            <div className="flex flex-col gap-1">
              <h1 id="login-title" className="text-lg font-semibold tracking-tight">
                Sign in to Libris
              </h1>
              <p className="text-[13px] text-fg-muted">Librarian accounts only.</p>
            </div>
          </div>

          {error && <Callout tone="danger" title={error} />}

          <Field
            label="Username"
            name="username"
            autoComplete="username"
            autoFocus
            required
            value={form.username}
            onChange={(e) => setForm((f) => ({ ...f, username: e.target.value }))}
          />
          <Field
            label="Password"
            name="password"
            type="password"
            autoComplete="current-password"
            required
            value={form.password}
            onChange={(e) => setForm((f) => ({ ...f, password: e.target.value }))}
          />

          <Button
            type="submit"
            variant="primary"
            icon={LogIn}
            disabled={login.isPending}
            className="w-full justify-center"
          >
            {login.isPending ? 'Signing in…' : 'Sign in'}
          </Button>

          <p className="text-center text-xs text-fg-subtle">
            No account? Ask an administrator to run <code className="font-mono">libris user add</code>.
          </p>
        </form>
      </main>
    </ThemeProvider>
  )
}
