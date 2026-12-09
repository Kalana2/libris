import { RotateCcw } from 'lucide-react'

import { useReturn } from '../hooks/mutations'
import { useToast } from '../hooks/useToast'
import { Button, type ButtonVariant } from './Button'

/** Returns one loan today, then confirms (or reports the server's refusal) in a toast. */
export function ReturnButton({
  loanId,
  title,
  variant = 'secondary',
}: {
  loanId: number
  title: string
  variant?: ButtonVariant
}) {
  const returnLoan = useReturn()
  const toast = useToast()

  async function run() {
    try {
      await returnLoan.mutateAsync(loanId)
      toast(`${title} returned`)
    } catch (e) {
      toast(`Couldn't return ${title}: ${e instanceof Error ? e.message : String(e)}`)
    }
  }

  return (
    <Button
      variant={variant}
      icon={RotateCcw}
      disabled={returnLoan.isPending}
      onClick={(e) => {
        e.stopPropagation() // don't also open the row it sits in
        void run()
      }}
    >
      {returnLoan.isPending ? 'Returning…' : 'Return'}
    </Button>
  )
}
