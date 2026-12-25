import { useQueryClient } from '@tanstack/react-query'
import { useState } from 'react'
import { ConfirmDialog } from '@/components/ui/ConfirmDialog'
import type { Item, ItemAction } from '../../types'
import { alone } from '../writes'
import { NotSent } from './actions'
import { draftsKey } from './review-drafts'

interface Question {
  title: string
  answer: (yes: boolean) => void
}

/**
 * Does what `can` offers: asks first where it must, one write of the item at a
 * time, and reads again after.
 */
export function useAct(worker: string, item: Item) {
  const queries = useQueryClient()
  const [question, setQuestion] = useState<Question | null>(null)
  const ask = (action: ItemAction, title: string): Promise<boolean> =>
    action.asks
      ? new Promise((answer) => setQuestion({ title, answer }))
      : Promise.resolve(true)
  /**
   * `false` when the person called it off. `work` has to read the drafts
   * itself: another window may have sent them while this one asked.
   */
  const act = async (
    action: ItemAction,
    title: string,
    work: () => Promise<void>,
  ): Promise<boolean> => {
    if (!(await ask(action, title))) return false
    const begun = await alone(draftsKey(worker, item.id), action, () =>
      work().finally(() => {
        // Not the files: the patches of a commit stay as they are.
        for (const what of ['item', 'threads'])
          void queries.invalidateQueries({
            queryKey: ['items', what, worker, item.id],
          })
      }),
    )
    if (!begun)
      throw new NotSent('Something else is still being sent. Nothing was sent.')
    return true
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
  return { act, dialog }
}
