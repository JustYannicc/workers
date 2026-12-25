import type { ItemAction, ItemAnswer } from '../types'

/**
 * What the page never does itself for now: it leads to the service instead.
 * The one place to change that.
 */
const LEFT_OUT = new Set(['merge', 'auto_merge', 'revert'])

export const allowed = (
  can: readonly ItemAction[] | null | undefined,
): ItemAction[] => (can ?? []).filter(({ action }) => !LEFT_OUT.has(action))

export const findAction = (
  can: readonly ItemAction[] | null | undefined,
  name: string,
): ItemAction | undefined => allowed(can).find(({ action }) => action === name)

interface Words {
  label: string
  /** Said once it is so. */
  done: string
  danger?: boolean
}

const WORDS: Record<string, Words> = {
  ready: { label: 'Ready for review', done: 'It is ready for review.' },
  draft: { label: 'Convert to draft', done: 'It is a draft now.' },
  update_branch: {
    label: 'Update branch',
    done: 'The branch is being updated.',
  },
  stop_auto_merge: {
    label: 'Turn off auto-merge',
    done: 'Auto-merge is off.',
  },
  leave_queue: { label: 'Leave the queue', done: 'It left the merge queue.' },
  move: { label: 'Move to…', done: 'It was moved.' },
  rerun: { label: 'Run failed checks again', done: 'The checks run again.' },
  unapprove: {
    label: 'Take back my approval',
    done: 'Your approval is taken back.',
  },
  close: { label: 'Close', done: 'It is closed.', danger: true },
  reopen: { label: 'Reopen', done: 'It is open again.' },
  delete_branch: {
    label: 'Delete branch',
    done: 'The branch is deleted.',
    danger: true,
  },
  comment: { label: 'Comment', done: 'The comment is posted.' },
  review: { label: 'Submit review', done: 'The review is sent.' },
  approve: { label: 'Approve', done: 'You approved it.' },
  edit: { label: 'Save', done: 'It is saved.' },
  labels: { label: 'Change labels', done: 'The labels are changed.' },
  assignees: { label: 'Change assignees', done: 'The assignees are changed.' },
  reviewers: { label: 'Request a review', done: 'The reviewers are changed.' },
  milestone: { label: 'Change milestone', done: 'The milestone is changed.' },
  resolve: { label: 'Resolve', done: 'The conversation is updated.' },
  delete: { label: 'Delete', done: 'It is deleted.', danger: true },
}

export function wordsOf({ action }: Pick<ItemAction, 'action'>): Words {
  const name = action.replaceAll('_', ' ')
  return (
    WORDS[action] ?? {
      label: name.charAt(0).toUpperCase() + name.slice(1),
      done: 'It is done.',
    }
  )
}

/** Asked first, or something to fill in, or not known here. */
export const opensDialog = (action: ItemAction): boolean =>
  action.asks ||
  !WORDS[action.action] ||
  !!wordsOf(action).danger ||
  !!action.needs?.length ||
  !!action.choices?.length

/**
 * They have a place of their own; reactions aren't offered yet, and watching
 * is a chat's.
 */
const ELSEWHERE = new Set([
  'comment',
  'review',
  'approve',
  'edit',
  'labels',
  'assignees',
  'reviewers',
  'milestone',
  'react',
  'watch',
])

/** T3's order of the menu, with a line between the groups. */
const GROUPS = [
  ['ready', 'draft'],
  ['update_branch', 'stop_auto_merge', 'leave_queue', 'move'],
  ['rerun', 'unapprove'],
  ['close', 'reopen'],
  ['delete_branch'],
]

export function menuGroups(answer: ItemAnswer): ItemAction[][] {
  const primary = primaryOf(answer)
  const rest = allowed(answer.can).filter(
    (action) =>
      !ELSEWHERE.has(action.action) &&
      !(primary?.kind === 'action' && primary.action === action),
  )
  const known = GROUPS.map((names) =>
    names.flatMap((name) => rest.filter(({ action }) => action === name)),
  )
  const other = rest.filter(
    ({ action }) => !GROUPS.some((names) => names.includes(action)),
  )
  return [other, ...known].filter((group) => group.length > 0)
}

export type Primary =
  | { kind: 'state' }
  | { kind: 'action'; action: ItemAction }
  | { kind: 'waits'; label: string }
  | { kind: 'link'; label: string; main?: boolean; why?: string }

/**
 * The one button that counts, in T3's order: how it ended, conflicts, ready
 * for review, a merge that is on its way, merge. The page leads to the
 * service where T3 would merge.
 */
export function primaryOf({ item, can }: ItemAnswer): Primary | null {
  const { category } = item.state
  if (category === 'merged' || category === 'closed') return { kind: 'state' }
  if (item.kind === 'issue') return null
  if (item.merge?.state === 'conflict')
    return { kind: 'link', label: 'Resolve conflicts' }
  const has = (name: string) => can.find(({ action }) => action === name)
  if (category === 'draft') {
    const ready = has('ready')
    return ready ? { kind: 'action', action: ready } : null
  }
  if (has('leave_queue')) return { kind: 'waits', label: 'In the merge queue' }
  if (has('stop_auto_merge'))
    return { kind: 'waits', label: 'Merges when it can' }
  const merge = has('merge') ?? has('auto_merge')
  if (!merge) return null
  return item.merge?.state === 'ready' && !merge.blocked
    ? { kind: 'link', label: 'Merge', main: true }
    : { kind: 'link', label: 'Open', why: merge.blocked?.why }
}
