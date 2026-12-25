import type {
  Check,
  CheckCounts,
  Item,
  ItemAnswer,
  ItemText,
  Late,
  OnLines,
  Person,
  Talk,
  TiedItem,
} from '../types'
import { DAY, ghost, me, people, renewer } from './basics.ts'
import { patchOf } from './code.ts'
import { codeOf } from './code-sets.ts'
import { sha } from './row.ts'
import { comment, commit, event, review, text } from './talk.ts'

/** What is known of an item beside its row. */
export interface Detail {
  body: ItemText
  /** The newest part of the conversation. */
  talk: Talk[]
  /** The parts before it, the oldest first. */
  older: Talk[][]
  checks: Check[]
  approvals: ItemAnswer['approvals']
  reviewers: NonNullable<ItemAnswer['reviewers']>
  ties: { relation: TiedItem['relation']; id: string }[]
  unread: string[]
  /** Threads that couldn't be read. */
  more?: number
  milestone?: { id: string; title: string }
  locked?: boolean
  archived?: boolean
  autoMerge?: boolean
  branchGone?: boolean
  /** Its answer is an older one. */
  late?: Late
  /** The base a page has seen; another one now is `base_moved`. */
  seenBase?: string
}

const JOBS: [group: string, names: string[]][] = [
  ['Test', ['types', 'units', 'browser', 'phone', 'database', 'old data']],
  ['Build', ['linux', 'mac', 'windows', 'container', 'documentation']],
  ['Lint', ['format', 'rules', 'spelling', 'links', 'sizes']],
  ['Security', ['packages', 'secrets', 'licences']],
  ['Preview', ['page', 'pictures', 'timetable', 'prices']],
]
const JOB_NAMES = JOBS.flatMap(([group, names]) =>
  names.map((name) => ({ group, name })),
)

/** As many checks as the row counts, the ones that need a look spread out. */
export function checksOf(item: Item, counts: CheckCounts): Check[] {
  const { total, failed, running, waiting } = counts
  const at = (n: number): Check['state'] =>
    n % 7 === 1 && Math.floor(n / 7) < failed
      ? 'failed'
      : n % 7 === 4 && Math.floor(n / 7) < running
        ? 'running'
        : 'passed'
  const states = Array.from({ length: total }, (_, n) => at(n))
  // Many of a kind don't fit in between: the last ones take the rest.
  for (const [state, wanted] of [
    ['failed', failed],
    ['running', running],
  ] as const) {
    let missing = wanted - states.filter((one) => one === state).length
    for (let n = total - 1; missing > 0; n -= 1)
      if (states[n] === 'passed') {
        states[n] = state
        missing -= 1
      }
  }
  for (let n = 0; n < (waiting ?? 0); n += 1) states.push('waiting')
  return states.map((state, n) => {
    const { group, name } = JOB_NAMES[n % JOB_NAMES.length]
    const again = Math.floor(n / JOB_NAMES.length)
    return {
      id: `check:${item.key}-${n + 1}`,
      group: state === 'waiting' ? 'Release' : group,
      name: state === 'waiting' ? 'try it out' : name + (again ? ' (old)' : ''),
      state,
      ...(state === 'failed' ? { name_of_state: 'failure' } : {}),
      ...(n % 3 === 0 ? { required: true } : {}),
      url: `https://${item.host}/${item.scope}/checks/${item.key}-${n + 1}`,
    }
  })
}

/**
 * Where a line with `words` is, counted in the patch itself. `from` is the
 * first of several lines.
 */
export function lineOf(
  item: Item,
  path: string,
  words: string,
  { from, ...more }: { from?: string; outdated?: boolean } = {},
): OnLines {
  const file = codeOf(item).find((one) => one.path === path)
  const patch = file && patchOf(file)
  let old = 0
  let now = 0
  let start: { old?: number; now?: number } | undefined
  for (const line of patch?.split('\n') ?? []) {
    const head = /^@@ -(\d+)(?:,\d+)? \+(\d+)/.exec(line)
    if (head) {
      old = Number(head[1]) - 1
      now = Number(head[2]) - 1
      continue
    }
    const added = line.startsWith('+')
    const removed = line.startsWith('-')
    if (!added) old += 1
    if (!removed) now += 1
    const numbers = {
      ...(added ? {} : { old }),
      ...(removed ? {} : { now }),
    }
    if (from && line.includes(from)) start = numbers
    if (!line.includes(words)) continue
    return {
      path,
      ...(file?.was ? { old_path: file.was } : {}),
      ...(added ? {} : { old_line: old }),
      ...(removed ? {} : { new_line: now }),
      ...(start?.old && !added ? { start_old_line: start.old } : {}),
      ...(start?.now && !removed ? { start_new_line: start.now } : {}),
      ...more,
      head_sha: item.branch?.head_sha ?? '',
    }
  }
  throw new Error(`No line with "${words}" in ${path}`)
}

const isHuman = (person: Person) =>
  person.id !== ghost.id && person.id !== renewer.id
/** Who could look at it: people of that host who didn't write it. */
const others = (item: Item) =>
  people[item.host].filter((one) => isHuman(one) && one.id !== item.author?.id)

const REMARKS = [
  'I tried it on the pier this morning. It holds.',
  'Can we say this in fewer words? People read it while they walk.',
  'Same here, with the evening ferry.',
  'The second case is still open, or do I read that wrong?',
  'Done in the last commit.',
  'Good point. I would rather do that in a step of its own.',
  'It fails when the list is **empty**:\n\n```ts\nfirst([]) // undefined\n```',
  'Thank you!',
  'Who decides that? It changes what the people at the counter see.',
  '> The second case is still open\n\nIt is covered by the last test.',
  'Works on my phone now.',
]
const PART = 30

function chatter(item: Item, count: number): Talk[] {
  const who = [...others(item), item.author ?? ghost]
  const opened = minutesOf(item.created_at)
  const step = (opened - minutesOf(item.updated_at)) / (count + 1)
  return Array.from({ length: count }, (_, n) =>
    comment(
      who[n % who.length],
      opened - step * (n + 1),
      REMARKS[n % REMARKS.length],
    ),
  )
}
const minutesOf = (at: string) => (Date.now() - Date.parse(at)) / 60_000

/** Everything about an item that is only known by its row. */
export function shortDetail(item: Item): Detail {
  const author = item.author ?? ghost
  const opened = minutesOf(item.created_at)
  const touched = minutesOf(item.updated_at)
  const isPull = item.kind === 'pull_request'
  const asked = item.review?.wants_me ? me[item.host] : others(item)[0]
  const state = item.review?.state ?? 'none'
  const said = state === 'approved' || state === 'changes_requested'
  const talk: Talk[] = [
    ...(isPull && item.branch
      ? [
          commit(author, opened + 30, sha(`${item.id} 1`), 'A first try'),
          commit(author, opened + 5, item.branch.head_sha, item.title),
        ]
      : []),
    ...chatter(item, item.comments ?? 0),
    ...(said
      ? [
          review(
            asked,
            touched,
            state,
            state === 'approved' ? undefined : 'One thing is missing: a test.',
          ),
        ]
      : []),
    ...(item.state.category === 'merged'
      ? [event(asked, touched, `merged it as ${sha(item.title).slice(0, 7)}`)]
      : []),
    ...(item.state.category === 'closed'
      ? [event(author, touched, 'closed it')]
      : []),
  ]
  const older: Talk[][] = []
  while (talk.length > PART + 10) older.push(talk.splice(0, PART))
  return {
    body: text(
      isPull
        ? `${item.title}.\n\n- [x] Tried by hand\n- [ ] Told the people at the counter`
        : `${item.title}. It happened again on ${opened > 7 * DAY ? 'Monday' : 'Wednesday'}.`,
    ),
    talk,
    older,
    checks: item.checks ? checksOf(item, item.checks) : [],
    approvals:
      isPull && state !== 'none'
        ? [{ needed: 1, by: state === 'approved' ? [asked] : [] }]
        : null,
    reviewers: state === 'none' ? [] : [{ who: asked, state }],
    ties: [],
    unread: [],
  }
}
