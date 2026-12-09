import { CheckCircle2 } from 'lucide-react'
import { type ReactNode, useCallback, useState } from 'react'

import { type Toast, ToastContext } from '../hooks/useToast'

const DURATION_MS = 4000

/**
 * Provides `useToast()` to everything inside it and shows the toasts in the
 * bottom-right corner. Screen readers announce them (`aria-live`).
 */
export function Toaster({ children }: { children: ReactNode }) {
  const [toasts, setToasts] = useState<Toast[]>([])

  const show = useCallback((message: string) => {
    const id = Date.now() + Math.random()
    setToasts((all) => [...all, { id, message }])
    setTimeout(() => setToasts((all) => all.filter((t) => t.id !== id)), DURATION_MS)
  }, [])

  return (
    <ToastContext.Provider value={show}>
      {children}
      <div aria-live="polite" className="pointer-events-none fixed right-4 bottom-4 z-50 flex flex-col gap-2">
        {toasts.map((toast) => (
          <div
            key={toast.id}
            role="status"
            className="flex items-center gap-2 rounded-lg bg-primary px-3.5 py-2.5 text-[13px] font-medium text-on-primary shadow-lg"
          >
            <CheckCircle2 size={16} aria-hidden className="opacity-80" />
            {toast.message}
          </div>
        ))}
      </div>
    </ToastContext.Provider>
  )
}
