import { Outlet } from 'react-router'

import { useHealth } from '../hooks/queries'
import { Sidebar } from './Sidebar'
import { Toaster } from './Toaster'

/**
 * The frame around every page: the sidebar on the app background, and the
 * page in a bordered panel inset by 8px (the Figma v2 layout).
 */
export function AppShell() {
  const health = useHealth()

  return (
    <Toaster>
      <div className="flex h-screen bg-app">
        <Sidebar />
        <div className="flex min-w-0 flex-1 flex-col py-2 pr-2">
          <main className="flex min-h-0 flex-1 flex-col overflow-hidden rounded-xl border border-line bg-surface shadow-xs">
            {health.isError && (
              <div
                role="alert"
                className="border-b border-line bg-danger-bg px-5 py-2 text-[13px] text-danger"
              >
                Can't reach the Libris server. Start it with{' '}
                <code className="font-mono">cargo run -- serve</code>.
              </div>
            )}
            <Outlet />
          </main>
        </div>
      </div>
    </Toaster>
  )
}
