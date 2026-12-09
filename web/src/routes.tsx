import type { RouteObject } from 'react-router'

import { AppShell } from './components/AppShell'
import { BooksPage } from './pages/BooksPage'
import { LoansPage } from './pages/LoansPage'
import { MembersPage } from './pages/MembersPage'
import { NotFound } from './pages/NotFound'
import { Placeholder } from './pages/Placeholder'

/** Every page of the app. Shared by the browser router and the tests. */
export const routes: RouteObject[] = [
  {
    path: '/',
    element: <AppShell />,
    children: [
      { index: true, element: <Placeholder crumbs={['Dashboard']} title="Dashboard" lesson={24} /> },
      { path: 'books', element: <BooksPage /> },
      { path: 'members', element: <MembersPage /> },
      { path: 'loans', element: <LoansPage key="loans" defaultView="open" title="Loans" /> },
      { path: 'overdue', element: <LoansPage key="overdue" defaultView="overdue" title="Overdue" /> },
      { path: '*', element: <NotFound /> },
    ],
  },
]
