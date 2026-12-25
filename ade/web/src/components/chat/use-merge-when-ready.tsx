/**
 * The question before "Merge" and "Merge when ready". One at a time for the
 * whole panel, and what it says never changes while it is open: a second
 * click, or a slower answer about another pull request, must not swap what is
 * confirmed.
 */
import { type ReactNode, useRef, useState } from 'react'
import { ConfirmDialog } from '@/components/ui/ConfirmDialog'
import type { GhRunner, PullRequestRef } from '@/lib/chat-aside'
import { errText } from '@/lib/errors'
import {
  type MergeMethod,
  type MergeSubject,
  mergeNow,
  mergeNowQuestion,
  mergeQuestion,
  mergeWhenReady,
  readMergeRules,
  readMergeSubject,
} from '@/lib/merge-when-ready'

export function useMergeWhenReady(
  onMerged: () => void,
  /** Why a merge now is no longer right, as the panel sees it since. */
  whyNot: (pr: PullRequestRef, head: string) => string | null,
): {
  /**
   * Opens the question; answers why there is none to ask, else null. `now`
   * merges at once, else GitHub does when nothing is missing any more.
   */
  ask: (
    gh: GhRunner,
    pr: PullRequestRef,
    now?: boolean,
  ) => Promise<string | null>
  dialog: ReactNode
} {
  const [asked, setAsked] = useState<{
    gh: GhRunner
    pr: PullRequestRef
    subject: MergeSubject
    /** Merged now, this way. */
    method?: MergeMethod
  } | null>(null)
  // From the click until the question is closed.
  const underWay = useRef(false)

  const ask = async (gh: GhRunner, pr: PullRequestRef, now = false) => {
    if (underWay.current) return null
    underWay.current = true
    const read = await Promise.all([
      readMergeSubject(gh, pr),
      now ? readMergeRules(pr) : null,
    ]).catch((err: unknown) => errText(err))
    if (typeof read === 'string') {
      // Or nothing could be asked again until the page is loaded anew.
      underWay.current = false
      return `Couldn't read how it stands: ${read}`
    }
    const [subject, rules] = read
    const problem =
      'problem' in subject
        ? subject.problem
        : rules && 'problem' in rules
          ? rules.problem
          : now
            ? subject.blocked
            : null
    if ('problem' in subject || problem) {
      underWay.current = false
      return problem
    }
    const method = rules && 'method' in rules ? rules.method : undefined
    setAsked({ gh, pr, subject, method })
    return null
  }

  const question =
    asked &&
    (asked.method
      ? mergeNowQuestion(asked.pr, asked.subject, asked.method)
      : mergeQuestion(asked.pr, asked.subject))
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
      blocked={asked?.method ? whyNot(asked.pr, asked.subject.head) : null}
      confirmLabel={asked?.method ? 'Merge' : 'Merge when ready'}
      busyLabel={asked?.method ? 'Merging…' : 'Telling GitHub…'}
      // It stays open until GitHub has answered, so a refusal is seen.
      onConfirm={async () => {
        if (!asked) return
        const { gh, pr, subject, method } = asked
        const error = await (method
          ? mergeNow(gh, pr, subject, method)
          : mergeWhenReady(gh, pr, subject.head))
        if (error) throw new Error(error)
        onMerged()
      }}
    />
  )
  return { ask, dialog }
}
