import { useQueryClient } from '@tanstack/react-query'
import { useState } from 'react'
import { ConfirmDialog } from '@/components/ui/ConfirmDialog'
import { runAction } from '../../data/calls'
import type { Item, ItemAction } from '../../types'

interface Question {
  title: string
  answer: (yes: boolean) => void
}

/** Runs what `can` offers: asks first where it must, reads again after. */
export function useAct(worker: string, item: Item) {
  const queries = useQueryClient()
  const [question, setQuestion] = useState<Question | null>(null)
  const readAgain = () => {
    for (const what of ['item', 'files'])
      void queries.invalidateQueries({
        queryKey: ['items', what, worker, item.id],
      })
  }
  const ask = (action: ItemAction, title: string): Promise<boolean> =>
    action.asks
      ? new Promise((answer) => setQuestion({ title, answer }))
      : Promise.resolve(true)
  const act = async (
    action: ItemAction,
    extra: Record<string, unknown>,
    title: string,
  ) => {
    if (!(await ask(action, title))) return false
    try {
      await runAction(action, extra)
      return true
    } finally {
      readAgain()
    }
  }
  const dialog = (
    <ConfirmDialog
      open={question !== null}
      onOpenChange={(open) => {
        if (!open) setQuestion(null)
      }}
      title={question?.title ?? ''}
      description={`${item.scope} ${item.label}: ${item.title}. Commit ${item.branch?.head_sha.slice(0, 7) ?? 'unknown'}.`}
      onConfirm={() => question?.answer(true)}
      onCancel={() => question?.answer(false)}
    />
  )
  return { act, ask, readAgain, dialog }
}
