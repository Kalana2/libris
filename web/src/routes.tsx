import type { RouteObject } from 'react-router'

import { AppShell } from './components/AppShell'
import { BooksPage } from './pages/BooksPage'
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
      {
        path: 'members',
        element: <Placeholder crumbs={['Library', 'Members']} title="Members" lesson={24} />,
      },
      { path: 'loans', element: <Placeholder crumbs={['Library', 'Loans']} title="Loans" lesson={24} /> },
      {
        path: 'overdue',
        element: <Placeholder crumbs={['Library', 'Overdue']} title="Overdue" lesson={24} />,
      },
      { path: '*', element: <NotFound /> },
    ],
  },
]
