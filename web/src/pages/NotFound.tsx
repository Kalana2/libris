import { Link } from 'react-router'

import { PageHeader } from '../components/PageHeader'

export function NotFound() {
  return (
    <>
      <PageHeader crumbs={['Not found']} />
      <div className="flex flex-1 flex-col items-center justify-center gap-2 p-8 text-center">
        <h1 className="text-sm font-semibold">Page not found</h1>
        <Link to="/" className="text-[13px] text-accent-fg hover:underline">
          Back to the dashboard
        </Link>
      </div>
    </>
  )
}
