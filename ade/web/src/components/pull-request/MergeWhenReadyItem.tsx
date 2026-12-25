// Copyright (c) 2026 T3 Tools Inc. (MIT, see ade/NOTICE)
// From apps/web/src/components/pullRequest/PullRequestActionsMenu.tsx.
import { useId } from 'react'
import { DropdownMenuCheckboxItem } from '@/components/ui/DropdownMenu'
import type { PullRequestRow } from '@/lib/chat-aside'
import { mergeQuestion } from '@/lib/merge-when-ready'
import { nothingMissing } from '@/lib/pull-request-button'
import { PressAgain } from './PressAgain'
import { useSecondClick } from './use-second-click'

/**
 * "Merge when ready" in a pull request's menu. The first click asks in the
 * item itself, the second one turns it on; turning it off takes one.
 */
export function MergeWhenReadyItem({
  pr,
  canWrite,
  canMerge,
  busy,
  onTurnOn,
  onTurnOff,
}: {
  pr: PullRequestRow
  canWrite: boolean
  /** The row's own button merges it now. */
  canMerge: boolean
  busy: boolean
  onTurnOn: () => void
  onTurnOff: () => void
}) {
  const reasonId = useId()
  const whyNot = () => {
    if (!canWrite) return 'needs gh'
    if (pr.state === 'draft') return 'draft'
    if (pr.autoMerge) return null
    if (!pr.merge) return 'not read yet'
    // GitHub would not wait any more. The row's button is for that; where it is
    // another one, as with a failing check nobody requires, this merges now.
    return canMerge && nothingMissing(pr.merge) ? 'ready: use Merge' : null
  }
  const reason = whyNot()
  const asks = pr.merge && !pr.autoMerge ? mergeQuestion(pr, pr.merge) : null
  const second = useSecondClick(
    [pr.repo, pr.number, pr.merge?.head, asks?.question].join(' '),
  )
  const armed = !reason && second.isArmed('merge') ? asks : null
  return (
    <>
      <DropdownMenuCheckboxItem
        box
        checked={pr.autoMerge}
        disabled={reason !== null || busy}
        aria-label={armed?.question ?? 'Merge when ready'}
        aria-describedby={reason ? reasonId : undefined}
        aria-description={asks?.what}
        // The second click closes the menu. A double click must not: it counts
        // as the first one, and would hide the question.
        closeOnClick={false}
        {...(asks ? second.props('merge', onTurnOn) : { onClick: onTurnOff })}
      >
        {armed ? (
          <span className="flex max-w-72 flex-col [overflow-wrap:anywhere]">
            {armed.question}
            <span className="text-meta">{armed.note}</span>
          </span>
        ) : (
          'Merge when ready'
        )}
        {reason ? (
          <span id={reasonId} className="ml-auto pl-3 text-meta">
            {reason}
          </span>
        ) : null}
      </DropdownMenuCheckboxItem>
      <PressAgain isArmed={armed !== null} />
    </>
  )
}
