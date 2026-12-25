/**
 * The question before "Merge". One at a time for the whole panel, and what it says never changes while it is open: a second
 * click, or a slower answer about another pull request, must not swap what is
 * confirmed.
 */
import { type ReactNode, useRef, useState } from 'react'
import { ConfirmDialog } from '@/components/ui/ConfirmDialog'
import { type GhRunner, NO_ANSWER, type PullRequestRef } from '@/lib/chat-aside'
import { errText } from '@/lib/errors'
import {
  type MergeMethod,
  type MergeSubject,
  mergeNow,
  mergeNowQuestion,
  readMergeRules,
  readMergeSubject,
} from '@/lib/merge-when-ready'

export function useMergeQuestion(
  /** After a yes, however it ended: how it stands is read again. `problem`:
   * nobody knows how it ended, and the question is closed. */
  answered: (pr: PullRequestRef, problem?: string) => void,
  /** Why it is no longer right, as the panel sees it since. */
  whyNot: (pr: PullRequestRef, subject: MergeSubject) => string | null,
): {
  /** Opens the question; answers why there is none to ask, else null. */
  ask: (gh: GhRunner, pr: PullRequestRef) => Promise<string | null>
  dialog: ReactNode
  /** The branch turned out to have a merge queue when a merge was asked about. */
  hasQueue: (pr: PullRequestRef, base?: string) => boolean
} {
  const [queues, setQueues] = useState<ReadonlySet<string>>(new Set())
  const [asked, setAsked] = useState<{
    gh: GhRunner
    pr: PullRequestRef
    subject: MergeSubject
    method: MergeMethod
  } | null>(null)
  // From the click until the question is closed.
  const underWay = useRef(false)

  const ask = async (gh: GhRunner, pr: PullRequestRef) => {
    if (underWay.current) return null
    underWay.current = true
    const read = await Promise.all([
      readMergeSubject(gh, pr),
      readMergeRules(pr),
    ]).catch((err: unknown) => errText(err))
    if (typeof read === 'string') {
      // Or nothing could be asked again until the page is loaded anew.
      underWay.current = false
      return `Couldn't read how it stands: ${read}`
    }
    const [subject, rules] = read
    if ('problem' in subject || 'problem' in rules || subject.blocked) {
      underWay.current = false
      if ('problem' in subject) return subject.problem
      return 'problem' in rules ? rules.problem : subject.blocked
    }
    if (rules.method === 'queue')
      setQueues((known) => new Set(known).add(`${pr.repo}@${subject.base}`))
    setAsked({ gh, pr, subject, method: rules.method })
    return null
  }

  const question =
    asked && mergeNowQuestion(asked.pr, asked.subject, asked.method)
  const dialog = (
    <ConfirmDialog
      open={asked !== null}
      onOpenChange={(open) => {
        if (open) return
        setAsked(null)
        underWay.current = false
      }}
      title={question?.title ?? ''}
      description={question?.description}
      blocked={asked && whyNot(asked.pr, asked.subject)}
      confirmLabel="Merge"
      busyLabel="Merging…"
      // It stays open until GitHub has answered, so a refusal is seen.
      onConfirm={async () => {
        if (!asked) return
        const { gh, pr, subject, method } = asked
        const error = await mergeNow(gh, pr, subject, method)
        // It may be merged: no "Retry" over a question that is out of date.
        if (error === NO_ANSWER) return answered(pr, error)
        answered(pr)
        if (error) throw new Error(error)
      }}
    />
  )
  return {
    ask,
    dialog,
    hasQueue: (pr, base) => queues.has(`${pr.repo}@${base}`),
  }
}
