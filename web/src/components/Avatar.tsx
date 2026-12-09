import { initials } from '../lib/books'

/** A round badge with a person's initials. */
export function Avatar({ name, size = 20 }: { name: string; size?: number }) {
  return (
    <span
      aria-hidden
      style={{ width: size, height: size, fontSize: Math.max(9, Math.round(size * 0.4)) }}
      className="grid shrink-0 place-items-center rounded-full bg-neutral-bg font-semibold text-neutral"
    >
      {initials(name)}
    </span>
  )
}
