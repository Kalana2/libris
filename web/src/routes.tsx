import type { RouteObject } from 'react-router'

import { AppShell } from './components/AppShell'
import { RequireSignIn } from './components/RequireSignIn'
import { BooksPage } from './pages/BooksPage'
import { DashboardPage } from './pages/DashboardPage'
import { LoginPage } from './pages/LoginPage'
import { LoansPage } from './pages/LoansPage'
import { MembersPage } from './pages/MembersPage'
import { NotFound } from './pages/NotFound'

/** Every page of the app. Shared by the browser router and the tests. */
export const routes: RouteObject[] = [
  { path: '/login', element: <LoginPage /> },
  {
    path: '/',
    element: (
      <RequireSignIn>
        <AppShell />
      </RequireSignIn>
    ),
    children: [
      { index: true, element: <DashboardPage /> },
      { path: 'books', element: <BooksPage /> },
      { path: 'members', element: <MembersPage /> },
      { path: 'loans', element: <LoansPage key="loans" defaultView="open" title="Loans" /> },
      { path: 'overdue', element: <LoansPage key="overdue" defaultView="overdue" title="Overdue" /> },
      { path: '*', element: <NotFound /> },
    ],
  },
]
