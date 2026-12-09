import type { LucideIcon } from 'lucide-react'
import type { ComponentProps } from 'react'

export type ButtonVariant = 'primary' | 'secondary' | 'ghost' | 'danger'

/** The four button types from the Figma v2 Button component. */
const VARIANTS: Record<ButtonVariant, string> = {
  primary: 'bg-primary text-on-primary hover:opacity-90',
  secondary: 'border border-line bg-surface text-fg shadow-xs hover:bg-hover',
  ghost: 'text-fg-muted hover:bg-hover hover:text-fg',
  danger: 'border border-line bg-surface text-danger shadow-xs hover:bg-danger-bg',
}

type ButtonProps = ComponentProps<'button'> & {
  variant?: ButtonVariant
  icon?: LucideIcon
}

/** A 32px button. Accepts every normal `<button>` prop (`onClick`, `disabled`, ...). */
export function Button({
  variant = 'secondary',
  icon: Icon,
  className = '',
  children,
  ...rest
}: ButtonProps) {
  return (
    <button
      type="button"
      {...rest}
      className={`inline-flex h-8 shrink-0 items-center gap-1.5 rounded-md px-3 text-[13px] font-medium disabled:cursor-not-allowed disabled:opacity-50 ${VARIANTS[variant]} ${className}`}
    >
      {Icon && <Icon size={16} aria-hidden />}
      {children}
    </button>
  )
}
