import { type ComponentProps, useId } from 'react'

type FieldProps = ComponentProps<'input'> & { label: string; hint?: string }

/** A labelled text input with an optional hint (Figma: Text Field). */
export function Field({ label, hint, className = '', ...input }: FieldProps) {
  const id = useId()
  const hintId = `${id}-hint`
  return (
    <div className={`flex flex-col gap-1.5 ${className}`}>
      <label htmlFor={id} className="text-[13px] font-medium">
        {label}
      </label>
      <input
        id={id}
        aria-describedby={hint ? hintId : undefined}
        {...input}
        className="h-9 rounded-md border border-line bg-surface px-3 text-sm outline-none placeholder:text-fg-subtle focus:border-accent focus:ring-3 focus:ring-accent/15"
      />
      {hint && (
        <p id={hintId} className="text-xs text-fg-subtle">
          {hint}
        </p>
      )}
    </div>
  )
}
