import type { Item, ItemAction, ItemText, Need } from '../types'
import { me } from './basics.ts'
import type { Detail } from './details.ts'

export const PULL = 'made-up::pr'
export const ISSUE = 'made-up::issue'

export const need = (
  field: string,
  name: string,
  required = false,
  of?: Need['of'],
): Need => ({
  field,
  name,
  required,
  ...(of ? { of } : {}),
  ...(field.startsWith('remove_') ? { removes: true } : {}),
})

export const act = (
  action: string,
  function_id: string,
  input: Record<string, unknown>,
  more: Partial<ItemAction> = {},
): ItemAction => ({ action, function_id, input, asks: false, ...more })

/** Choices that fill a field: what they are called, and the field itself. */
export const oneOf = (
  field: string,
  name: string,
  required: boolean,
  choices: { id: string; name: string; needs?: Need[] }[],
) => ({
  choices,
  needs: [
    { ...need(field, name, required), values: choices.map(({ id }) => id) },
  ],
})

const METHODS = oneOf('method', 'How', true, [
  { id: 'squash', name: 'Squash and merge' },
  { id: 'merge', name: 'Create a merge commit' },
  { id: 'rebase', name: 'Rebase and merge' },
])
const UNSENT = {
  why: 'A review of yours waits on GitHub. Send or discard it there first.',
}

function whyNot({ merge, state, checks, review }: Item): ItemAction['blocked'] {
  if (!merge || merge.state === 'ready') return null
  const name = merge.name ?? null
  const why = {
    conflict: 'It has conflicts with the branch it goes into.',
    unknown: 'GitHub is still working out whether it can go in.',
    waiting: 'It waits in the merge queue, in place 3.',
    blocked: [
      review?.state === 'waiting' && 'A review is missing.',
      review?.state === 'changes_requested' && 'Changes were asked for.',
      checks?.failed && `${checks.failed} of its checks failed.`,
      checks?.running && `Not done yet: ${checks.running} of its checks.`,
      checks?.waiting && `Wait for a person: ${checks.waiting} of its checks.`,
    ]
      .filter(Boolean)
      .join(' '),
  }[merge.state]
  if (state.category === 'draft') return { why: 'It is a draft.', name }
  return { why: why || 'A rule of the branch it goes into is not met.', name }
}

/** What can be set on every item, open or not. */
function settings(prefix: string, id: string, body: ItemText): ItemAction[] {
  const cut = body.cut === true
  const edit = `${prefix}::edit`
  return [
    act(
      'edit',
      edit,
      { id, was: body.value },
      {
        // With only the start of a text, saving it would delete the rest.
        needs: [
          need('title', 'Title'),
          ...(cut ? [] : [need('body', 'Description')]),
        ],
      },
    ),
    act(
      'labels',
      edit,
      { id },
      {
        needs: [
          need('add_labels', 'Labels to add', false, 'labels'),
          need('remove_labels', 'Labels to take away', false, 'labels'),
        ],
      },
    ),
    act(
      'assignees',
      edit,
      { id },
      {
        needs: [
          need('add_assignees', 'People to add', false, 'people'),
          need('remove_assignees', 'People to take away', false, 'people'),
        ],
      },
    ),
    act(
      'milestone',
      edit,
      { id },
      {
        needs: [
          need('milestone', 'Milestone', false, 'milestone'),
          need('remove_milestone', 'Take it out', false, 'boolean'),
        ],
      },
    ),
  ]
}

function ofPull(item: Item, detail: Detail): ItemAction[] {
  const { id, branch } = item
  const mine = item.author?.id === me[item.host].id
  const open = ['open', 'draft'].includes(item.state.category)
  const seen = { id, head_sha: branch?.head_sha, base: branch?.base }
  const unsent = detail.unread.includes('own_unsent_review') ? UNSENT : null
  // One host takes comments on lines with a review, the other one by one.
  const together = item.host === 'github.com'
  const all: ItemAction[] = [
    act(
      'comment',
      `${PULL}::comment`,
      { id },
      {
        needs: [
          need('body', 'Comment', true),
          ...(together || !open ? [] : [need('on', 'Line', false, 'line')]),
        ],
        blocked: detail.locked ? { why: 'Its conversation is locked.' } : null,
      },
    ),
    ...settings(PULL, id, detail.body),
  ]
  if (!open) {
    if (item.state.category === 'merged')
      all.push(act('revert', `${PULL}::revert`, { id }, { asks: true }))
    else all.push(act('reopen', `${PULL}::reopen`, { id }))
    if (!detail.branchGone && !branch?.fork)
      all.push(
        act('delete_branch', `${PULL}::delete-branch`, seen, { asks: true }),
      )
    return all
  }

  const event = oneOf('event', 'What it comes to', true, [
    { id: 'comment', name: 'Comment' },
    ...(mine ? [] : [{ id: 'request-changes', name: 'Ask for changes' }]),
  ])
  all.push(
    act(
      'review',
      `${PULL}::review`,
      { id, commit_sha: branch?.head_sha },
      {
        ...event,
        needs: [
          ...event.needs,
          need('body', 'Review'),
          ...(together
            ? [need('comments', 'Comments on lines', false, 'line_comments')]
            : []),
        ],
        blocked: unsent,
      },
    ),
  )
  if (!mine)
    all.push(
      act(
        'approve',
        `${PULL}::review`,
        { id, commit_sha: branch?.head_sha, event: 'approve' },
        {
          needs: [need('body', 'Review')],
          asks: detail.autoMerge === true,
          blocked: unsent,
        },
      ),
    )
  const approval = detail.talk.find(
    ({ kind, name, who }) =>
      kind === 'review' && name === 'approved' && who?.id === me[item.host].id,
  )
  if (approval)
    all.push(
      act(
        'unapprove',
        `${PULL}::dismiss-review`,
        { id, review_id: approval.id },
        {
          needs: [need('message', 'Why', true)],
        },
      ),
    )
  const queued = item.merge?.state === 'waiting'
  all.push(
    act('merge', `${PULL}::merge`, seen, {
      ...METHODS,
      asks: true,
      blocked: whyNot(item),
    }),
  )
  if (queued) all.push(act('leave_queue', `${PULL}::leave-queue`, { id }))
  else if (detail.autoMerge)
    all.push(act('stop_auto_merge', `${PULL}::disable-auto-merge`, { id }))
  else
    all.push(
      act(
        'auto_merge',
        `${PULL}::merge`,
        { ...seen, auto: true },
        {
          ...METHODS,
          asks: true,
        },
      ),
    )
  all.push(
    item.state.category === 'draft'
      ? act('ready', `${PULL}::ready`, { id })
      : act('draft', `${PULL}::ready`, { id, undo: true }),
    act('update_branch', `${PULL}::update-branch`, seen, {
      blocked:
        item.merge?.state === 'conflict'
          ? { why: 'Its conflicts have to be solved first.', name: 'dirty' }
          : null,
    }),
    act(
      'reviewers',
      `${PULL}::edit`,
      { id },
      {
        needs: [
          need('add_reviewers', 'People to ask', false, 'people'),
          need(
            'remove_reviewers',
            'People not to ask any more',
            false,
            'people',
          ),
        ],
      },
    ),
    act('close', `${PULL}::close`, { id }),
  )
  if (item.checks?.failed)
    all.push(
      act(
        'rerun',
        `${PULL}::rerun`,
        { id, failed: true },
        {
          asks: true,
          blocked: item.checks.running
            ? { why: 'Other jobs of this run are not done yet.' }
            : null,
        },
      ),
    )
  return all
}

function ofIssue(item: Item, detail: Detail): ItemAction[] {
  const { id, state } = item
  const all = [
    act(
      'comment',
      `${ISSUE}::comment`,
      { id },
      {
        needs: [need('body', 'Comment', true)],
      },
    ),
    ...settings(ISSUE, id, detail.body),
  ]
  if (state.category === 'closed')
    return [...all, act('reopen', `${ISSUE}::reopen`, { id })]
  all.push(
    act(
      'close',
      `${ISSUE}::close`,
      { id },
      {
        ...oneOf('reason', 'Why', false, [
          { id: 'completed', name: 'Done' },
          { id: 'not-planned', name: 'Not planned' },
        ]),
      },
    ),
  )
  // Only some places have states of their own between open and closed.
  if (state.name)
    all.push(
      act(
        'move',
        `${ISSUE}::move`,
        { id },
        {
          ...oneOf('to', 'Where to', true, [
            { id: 'to-do', name: 'To do' },
            { id: 'in-progress', name: 'In progress' },
            {
              id: 'done',
              name: 'Done',
              needs: [
                {
                  ...need('resolution', 'How it ended', true),
                  values: ['Repaired', 'Cannot be repaired', 'Not a fault'],
                },
              ],
            },
          ]),
        },
      ),
    )
  return all
}

export function canDo(item: Item, detail: Detail): ItemAction[] {
  if (detail.archived) return []
  return item.kind === 'issue' ? ofIssue(item, detail) : ofPull(item, detail)
}
