import { Hammer } from 'lucide-react'

import { PageHeader } from '../components/PageHeader'

/** A page that is not built yet. Each one is replaced in a later lesson. */
export function Placeholder({ crumbs, title, lesson }: { crumbs: string[]; title: string; lesson: number }) {
  return (
    <>
      <PageHeader crumbs={crumbs} />
      <div className="flex flex-1 flex-col items-center justify-center gap-2 p-8 text-center">
        <Hammer size={20} className="text-fg-subtle" />
        <h1 className="text-sm font-semibold">{title}</h1>
        <p className="text-[13px] text-fg-muted">This page is built in Lesson {lesson}.</p>
      </div>
    </>
  )
}
