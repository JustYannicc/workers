import type {
  Item,
  LineComment,
  OnLines,
  Person,
  StateCategory,
  Talk,
  TalkReply,
} from '../types'
import { failure, labels as LABELS, me, people } from './basics.ts'
import { ISSUE, PULL } from './can.ts'
import { codeOf } from './code-sets.ts'
import type { Detail } from './details.ts'
import { MILESTONES, sameHead, versionOf } from './read.ts'
import { checks, sha } from './row.ts'
import { change, detailOf, rowOf } from './state.ts'
import { comment, commit, event, reply, review, text, thread } from './talk.ts'

/** What a write is given; each one reads its own fields. */
export interface WriteInput extends Partial<LineComment> {
  id: string
  // biome-ignore lint/suspicious/noExplicitAny: the fields differ by function
  [field: string]: any
}
type Write = (input: WriteInput) => unknown

const invalid = (why: string) => failure('invalid', why)

/** Adds to the conversation, as if it had just been said. */
const say = (
  id: string,
  entries: Talk[],
  row: Partial<Item> = {},
  detail: Partial<Detail> = {},
) =>
  change(id, row, {
    talk: [...detailOf(rowOf(id)).talk, ...entries],
    ...detail,
  })
const mine = (id: string) => me[rowOf(id).host]
const tell = (id: string, name: string) => event(mine(id), 0, name)

function wanted(body: unknown): string {
  if (typeof body === 'string' && body.trim()) return body
  throw invalid('Write something first.')
}

/** `ghost` is of no host, so a name that isn't known stays a name. */
const person = (id: string, name: string): Person =>
  people[rowOf(id).host].find((one) => one.id === name) ?? { id: name, name }

/** A comment on a line lands on what was seen, or is refused. */
function onLine(item: Item, on: OnLines, body: string): Talk {
  sameHead(item, on.head_sha)
  if ((on.version ?? undefined) !== versionOf(item))
    throw invalid('This comment belongs to another version of the code.')
  if (!codeOf(item).some(({ path }) => path === on.path))
    throw invalid(`${on.path} is not part of it.`)
  return thread(me[item.host], 0, on, wanted(body))
}

const JOKES: Record<string, (id: string) => unknown> = {
  '/push': (id) => push(id),
  '/base': (id) => moveBase(id),
}

function addComment({ id, body, on }: WriteInput) {
  const item = rowOf(id)
  // Words that let a bad moment be tried from the page itself.
  const joke = JOKES[String(body).trim()]
  if (joke) return joke(id)
  if (String(body).trim() === '/fail')
    throw failure('timeout', "GitHub didn't answer in 30 seconds.")
  const said = on
    ? onLine(item, on, wanted(body))
    : comment(mine(id), 0, wanted(body))
  say(id, [said], { comments: (item.comments ?? 0) + 1 })
  return { id: said.id, url: item.url }
}

/** Somebody else pushes: a new head, and a ticked file that changed. */
export function push(id: string) {
  const item = rowOf(id)
  if (!item.branch) throw invalid('Nobody can push to an issue.')
  const author = item.author ?? mine(id)
  const head_sha = sha(`${item.branch.head_sha} pushed`)
  for (const file of codeOf(item))
    if (file.viewed) {
      file.viewed = false
      file.changed_since = true
      break
    }
  const total = item.checks?.total ?? 0
  say(
    id,
    [commit(author, 0, head_sha, 'One more thing')],
    {
      branch: { ...item.branch, head_sha },
      ...(total ? { checks: checks(0, 0, total) } : {}),
    },
    {
      checks: detailOf(item)
        .checks.filter(
          ({ state }) => state !== 'waiting' && state !== 'skipped',
        )
        .map(({ optional: _, name_of_state: __, ...check }) => ({
          ...check,
          state: 'running',
        })),
    },
  )
  return { head_sha }
}

/** It goes into another branch now. */
export function moveBase(id: string) {
  const { branch, scope } = rowOf(id)
  if (!branch) throw invalid('An issue goes nowhere.')
  const base = branch.base === 'next' ? 'main' : 'next'
  say(id, [tell(id, `moved it from ${branch.base} to ${base}`)], {
    branch: { ...branch, base, base_sha: sha(`${scope} ${base}`) },
  })
  return { base }
}

const setState =
  (category: StateCategory, words: string, row: Partial<Item> = {}): Write =>
  ({ id }) => {
    say(id, [tell(id, words)], { state: { category }, ...row })
    return { state: category }
  }

/** Labels and people are added and taken away, never sent as a whole list. */
function edit(input: WriteInput) {
  const { id, title, body, was } = input
  const item = rowOf(id)
  const detail = detailOf(item)
  const row: Partial<Item> = {}
  const more: Partial<Detail> = {}
  const said: Talk[] = []
  const without = <One extends { id?: string; name: string }>(
    list: One[] | null | undefined,
    names: string[] = [],
  ) => (list ?? []).filter((one) => !names.includes(one.id ?? one.name))

  if (title !== undefined) row.title = wanted(title)
  if (body !== undefined && was !== undefined && was !== detail.body.value)
    throw failure('changed', 'The description is not what `was` says.')
  if (body !== undefined) more.body = { ...detail.body, value: String(body) }
  if (input.add_labels || input.remove_labels) {
    const colors = new Map(
      Object.values(LABELS).map((label) => [label.name, label]),
    )
    row.labels = [
      ...without(item.labels, [
        ...(input.remove_labels ?? []),
        ...(input.add_labels ?? []),
      ]),
      ...(input.add_labels ?? []).map(
        (name: string) => colors.get(name) ?? { name },
      ),
    ]
  }
  if (input.add_assignees || input.remove_assignees) {
    const added: string[] = input.add_assignees ?? []
    row.assignees = [
      ...without(item.assignees, [...(input.remove_assignees ?? []), ...added]),
      ...added.map((name) => person(id, name)),
    ]
    for (const name of added) said.push(tell(id, `assigned it to ${name}`))
  }
  if (input.add_reviewers || input.remove_reviewers) {
    const added: string[] = input.add_reviewers ?? []
    const gone = [...(input.remove_reviewers ?? []), ...added]
    more.reviewers = [
      ...detail.reviewers.filter(({ who }) => !gone.includes(who.id)),
      ...added.map((name) => ({ who: person(id, name), state: 'waiting' })),
    ]
    for (const name of added) said.push(tell(id, `asked ${name} for a review`))
  }
  if (input.remove_milestone) more.milestone = undefined
  else if (input.milestone) {
    const found = MILESTONES.find((one) => one.id === input.milestone)
    if (!found) throw invalid('There is no such milestone.')
    more.milestone = { id: found.id, title: found.name }
    said.push(tell(id, `put it in ${found.name}`))
  }
  say(id, said, row, more)
  return { id }
}

function addReview({
  id,
  event: ends,
  body,
  comments,
  commit_sha,
}: WriteInput) {
  const item = rowOf(id)
  sameHead(item, commit_sha)
  if (detailOf(item).unread.includes('own_unsent_review'))
    throw invalid('A review of yours waits on GitHub.')
  const lines = ((comments ?? []) as LineComment[]).map((one) =>
    onLine(item, one.on, one.body),
  )
  const name = (
    {
      approve: 'approved',
      'request-changes': 'changes_requested',
      comment: 'commented',
    } as const
  )[ends as string]
  if (!name) throw invalid('What does the review come to?')
  if (name === 'commented' && lines.length === 0) wanted(body)
  const who = mine(id)
  const { reviewers } = detailOf(item)
  say(
    id,
    [review(who, 0, name, body || undefined), ...lines],
    {
      review: name === 'commented' ? item.review : { state: name },
      comments: (item.comments ?? 0) + lines.length,
    },
    {
      reviewers: [
        ...reviewers.filter((one) => one.who.id !== who.id),
        { who, state: name },
      ],
    },
  )
  return { state: name, comments: lines.length }
}

/** Changes an entry or an answer in one, wherever it stands. */
function inTalk(
  id: string,
  entryId: string,
  with_: (entry: Talk | TalkReply) => Partial<Talk> | null,
  row: Partial<Item> = {},
) {
  let found = false
  const each = <Entry extends Talk | TalkReply>(list: Entry[]): Entry[] =>
    list.flatMap((entry) => {
      if (entry.id !== entryId)
        return 'replies' in entry && entry.replies
          ? [{ ...entry, replies: each(entry.replies) }]
          : [entry]
      found = true
      const changed = with_(entry)
      return changed ? [{ ...entry, ...changed }] : []
    })
  const { talk, older } = detailOf(rowOf(id))
  const detail = { talk: each(talk), older: older.map(each) }
  if (!found) throw failure('not_found', 'This comment is gone.')
  change(id, row, detail)
  return { id: entryId }
}

/** What is changed or deleted is what the person saw. */
const seen = (entry: Talk | TalkReply, was: unknown) => {
  if (was !== undefined && was !== entry.body?.value)
    throw failure('changed', 'That comment says something else than `was`.')
}

function merge(input: WriteInput) {
  const { id, head_sha, base, auto, method } = input
  const item = rowOf(id)
  sameHead(item, head_sha)
  if (base !== item.branch?.base)
    throw failure('base_moved', `It goes into ${item.branch?.base} now.`)
  if (!method) throw invalid('How is it merged?')
  if (auto && item.merge?.state !== 'ready') {
    say(id, [tell(id, 'turned on auto-merge')], {}, { autoMerge: true })
    return { state: 'waiting' }
  }
  if (item.merge?.state !== 'ready') throw invalid('It cannot go in now.')
  say(id, [tell(id, `merged it as ${sha(id).slice(0, 7)}`)], {
    state: { category: 'merged' },
    merge: null,
  })
  return { state: 'merged' }
}

function move({ id, to, resolution }: WriteInput) {
  const name = { 'to-do': 'To do', 'in-progress': 'In progress', done: 'Done' }[
    to as string
  ]
  if (!name) throw invalid('Where to?')
  if (to === 'done') wanted(resolution)
  say(id, [tell(id, `moved it to ${name}`)], {
    state: { category: to === 'done' ? 'closed' : 'open', name },
  })
  return { state: name }
}

export const writes: Record<string, Write> = {
  [`${PULL}::comment`]: addComment,
  [`${PULL}::edit`]: edit,
  [`${PULL}::review`]: addReview,
  [`${PULL}::dismiss-review`]: ({ id, review_id, message }) =>
    inTalk(
      id,
      review_id,
      () => ({ name: 'dismissed', body: text(wanted(message)) }),
      { review: { state: 'waiting', left: 1 } },
    ),
  [`${PULL}::merge`]: merge,
  [`${PULL}::leave-queue`]: ({ id }) => {
    say(id, [tell(id, 'took it out of the merge queue')], {
      merge: { state: 'ready' },
    })
    return { id }
  },
  [`${PULL}::disable-auto-merge`]: ({ id }) => {
    say(id, [tell(id, 'turned off auto-merge')], {}, { autoMerge: false })
    return { id }
  },
  [`${PULL}::ready`]: (input) =>
    input.undo
      ? setState('draft', 'made it a draft')(input)
      : setState('open', 'marked it as ready for review')(input),
  [`${PULL}::close`]: setState('closed', 'closed it'),
  [`${PULL}::reopen`]: setState('open', 'opened it again'),
  [`${PULL}::update-branch`]: ({ id, head_sha }) => {
    sameHead(rowOf(id), head_sha)
    return push(id)
  },
  [`${PULL}::delete-branch`]: ({ id }) => {
    say(id, [tell(id, 'deleted the branch')], {}, { branchGone: true })
    return { id }
  },
  [`${PULL}::revert`]: ({ id }) => {
    say(id, [tell(id, 'opened a pull request that takes it back')])
    return { id }
  },
  [`${PULL}::rerun`]: ({ id }) => {
    const item = rowOf(id)
    const { passed = 0, failed = 0, running = 0 } = item.checks ?? {}
    change(
      id,
      { checks: checks(passed, 0, running + failed) },
      {
        checks: detailOf(item).checks.map((check) =>
          check.state === 'failed' && !check.optional
            ? { ...check, state: 'running', name_of_state: null }
            : check,
        ),
      },
    )
    return { running: running + failed }
  },
  [`${PULL}::reply`]: ({ id, thread_id, body }) => {
    const answer = reply(mine(id), 0, wanted(body))
    inTalk(id, thread_id, (entry) => ({
      replies: [...((entry as Talk).replies ?? []), answer],
    }))
    return { id: answer.id }
  },
  [`${PULL}::resolve`]: ({ id, thread_id, resolved }) =>
    inTalk(id, thread_id, () => ({ resolved })),
  [`${PULL}::view-file`]: ({ id, path, viewed }) => {
    const file = codeOf(rowOf(id)).find((one) => one.path === path)
    if (!file) throw failure('not_found', 'This file is not part of it.')
    file.viewed = viewed === true
    file.changed_since = false
    return { viewed: file.viewed }
  },
  [`${ISSUE}::comment`]: addComment,
  [`${ISSUE}::edit`]: edit,
  [`${ISSUE}::close`]: ({ id, reason }) =>
    setState(
      'closed',
      reason === 'not-planned' ? 'closed it as not planned' : 'closed it',
    )({ id }),
  [`${ISSUE}::reopen`]: setState('open', 'opened it again'),
  [`${ISSUE}::move`]: move,
  'made-up::comment::edit': ({ id, comment_id, was, body }) =>
    inTalk(id, comment_id, (entry) => {
      seen(entry, was)
      return { body: text(wanted(body)) }
    }),
  'made-up::comment::delete': ({ id, comment_id, was }) =>
    inTalk(id, comment_id, (entry) => {
      seen(entry, was)
      return null
    }),
  // The format has no place for reactions yet: it is taken, and not shown.
  'made-up::comment::react': ({ id, comment_id }) =>
    inTalk(id, comment_id, () => ({})),
  /** Only for trying: somebody else pushes, or changes where it goes. */
  'made-up::pr::push': ({ id }) => push(id),
  'made-up::pr::move-base': ({ id }) => moveBase(id),
}
