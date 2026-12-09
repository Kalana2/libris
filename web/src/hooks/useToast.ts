import { createContext, useContext } from 'react'

export interface Toast {
  id: number
  message: string
}

/** Shows a short confirmation such as "Sapiens repaired". */
export type ShowToast = (message: string) => void

export const ToastContext = createContext<ShowToast | null>(null)

/** The `show` function of the nearest `<Toaster>`. */
export function useToast(): ShowToast {
  const show = useContext(ToastContext)
  if (!show) throw new Error('useToast must be used inside <Toaster>')
  return show
}
