// Copyright (c) 2026 T3 Tools Inc. (MIT, see ade/NOTICE)
// From apps/web/src/components/pullRequest/PullRequestActionsMenu.tsx.
import { useId, useRef } from 'react'
import { DropdownMenuCheckboxItem } from '@/components/ui/DropdownMenu'
import type { PullRequestRow } from '@/lib/chat-aside'
import { mergeQuestion } from '@/lib/merge-when-ready'
import { buildsOn, nothingMissing } from '@/lib/pull-request-button'
import { PressAgain } from './PressAgain'
import { useSecondClick } from './use-second-click'

/** As long as the question stands. */
const ANSWERS_MS = 3_000

/**
 * "Merge when ready" in a pull request's menu. The first click asks in the
 * item itself, the second one turns it on; turning it off takes one.
 */
export function MergeWhenReadyItem({
  pr,
  canWrite,
  canMerge,
  busy,
  problem,
  onTopOf,
  queues,
  onTurnOn,
  onTurnOff,
}: {
  pr: PullRequestRow
  canWrite: boolean
  /** The row's own button merges it now. */
  canMerge: boolean
  busy: boolean
  /** Why nobody can say how it stands; without one it is being read. */
  problem?: string
  /** The open pull request it is built on: that one goes in first. */
  onTopOf?: number
  /** The branch it goes into is known to have a merge queue. */
  queues?: boolean
  onTurnOn: () => void
  onTurnOff: () => void
}) {
  const reasonId = useId()
  const whyNot = () => {
    if (!canWrite) return 'needs gh'
    if (pr.state === 'draft') return 'draft'
    if (pr.autoMerge) return null
    if (onTopOf !== undefined) return buildsOn(onTopOf)
    if (!pr.merge) return problem ?? 'reading…'
    // GitHub would not wait any more. The row's button is for that; where it is
    // another one, as with a failing check nobody requires, this merges now.
    return canMerge && nothingMissing(pr.merge) ? 'ready: use Merge' : null
  }
  const reason = whyNot()
  const asks =
    pr.merge && !pr.autoMerge ? mergeQuestion(pr, pr.merge, queues) : null
  const second = useSecondClick(
    [pr.repo, pr.number, pr.merge?.head, asks?.question].join(' '),
  )
  const askedAt = useRef(0)
  const toggle = asks
    ? second.props('merge', onTurnOn)
    : {
        onClick: () => {
          // Somebody else turned it on since the question: this click was the
          // yes to it, and must not turn it off.
          const isAnswer = Date.now() - askedAt.current < ANSWERS_MS
          askedAt.current = 0
          if (!isAnswer) onTurnOff()
        },
      }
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
        {...toggle}
        onClick={(event) => {
          toggle.onClick(event)
          if (asks) askedAt.current = Date.now()
        }}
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
          <span
            id={reasonId}
            className="ml-auto max-w-36 pl-3 text-meta [overflow-wrap:anywhere]"
          >
            {reason}
          </span>
        ) : null}
      </DropdownMenuCheckboxItem>
      <PressAgain isArmed={armed !== null} />
    </>
  )
}
