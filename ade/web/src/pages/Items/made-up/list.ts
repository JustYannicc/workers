import type {
  Item,
  ItemFilters,
  Late,
  ListAnswer,
  ListRequest,
  Problem,
  Source,
} from '../types'
import { isIn } from './basics'
import { ago, ahead, DAY, failure, me } from './basics.ts'
import { detailOf, rows } from './state.ts'

const FILTERS = [
  'author',
  'assignee',
  'reviewer',
  'labels',
  'not_labels',
  'draft',
  'review',
]
const source = (host: string, name: string, more: Partial<Source>): Source => ({
  id: `made-up:${host}`,
  provider: 'github',
  name,
  host,
  account: me[host].id,
  me: me[host].id,
  kinds: ['pull_request', 'issue'],
  states: ['open', 'closed', 'merged', 'all'],
  filters: FILTERS,
  sorts: ['updated', 'created', 'oldest'],
  ...more,
})
export const sources: Source[] = [
  source('github.com', 'GitHub', {
    filters: [...FILTERS, 'checks'],
    views: [{ id: 'quiet', name: 'Quiet for a week' }],
  }),
  // Can't filter by checks: its rows are left out then, and it says so.
  source('git.example.com', 'North Pier', {}),
]

const isMe = (item: Item, id?: string) => id === me[item.host].id
const isMine = {
  author: (item: Item) => isMe(item, item.author?.id),
  review: (item: Item) => item.review?.wants_me === true,
  assignee: (item: Item) =>
    item.assignees?.some(({ id }) => isMe(item, id)) ?? false,
  any: (item: Item): boolean =>
    isMine.author(item) || isMine.review(item) || isMine.assignee(item),
}

function inState({ state }: Item, wanted: ListRequest['state'] = 'open') {
  if (wanted === 'all') return true
  if (wanted === 'open')
    return state.category === 'open' || state.category === 'draft'
  return state.category === wanted
}

function passes(item: Item, filters: ItemFilters): boolean {
  const { author, assignee, reviewer, labels, not_labels, draft } = filters
  const has = (name: string) =>
    item.labels?.some((label) => label.name === name) ?? false
  const checks = item.checks
  return (
    (!author || item.author?.id === author) &&
    (!assignee || !!item.assignees?.some(({ id }) => id === assignee)) &&
    (!reviewer ||
      detailOf(item).reviewers.some(({ who }) => who.id === reviewer)) &&
    (labels ?? []).every(has) &&
    !(not_labels ?? []).some(has) &&
    (draft === undefined || (item.state.category === 'draft') === draft) &&
    (!filters.review || (item.review?.state ?? 'none') === filters.review) &&
    (!filters.checks ||
      (!!checks &&
        {
          failed: checks.failed > 0,
          running: checks.running > 0,
          passed: checks.passed > 0 && checks.passed === checks.total,
        }[filters.checks]))
  )
}

function found(item: Item, search: string): boolean {
  const words = search.toLowerCase().split(/\s+/).filter(Boolean)
  const text = [
    item.title,
    item.scope,
    item.author?.name,
    item.author?.id,
    ...(item.labels ?? []).map(({ name }) => name),
  ]
    .join(' ')
    .toLowerCase()
  return words.every(
    (word) =>
      word === item.label ||
      word === item.key ||
      word === item.url.toLowerCase() ||
      text.includes(word),
  )
}

/** The bad days: words in the search that make the answer a bad one. */
interface BadDay {
  problems?: Problem[]
  late?: Late
  hides?: (item: Item) => boolean
}
const BAD_DAYS: Record<string, () => BadDay> = {
  'problem:limit': () => {
    const problem: Problem = {
      code: 'rate_limited',
      message: 'GitHub allows no more questions for now.',
      source: 'made-up:github.com',
      retry_at: ahead(24),
    }
    return { problems: [problem], late: { since: ago(37), problem } }
  },
  'problem:place': () => ({
    problems: [
      {
        code: 'not_found',
        message: "Not found, or this account can't see it.",
        source: 'made-up:git.example.com',
        place: 'north-pier/warehouse',
        account: 'mholt',
      },
    ],
    hides: ({ scope }) => scope === 'north-pier/warehouse',
  }),
  'problem:signed-out': () => ({
    problems: [
      {
        code: 'not_signed_in',
        message: 'Nobody is signed in at git.example.com.',
        source: 'made-up:git.example.com',
        sign_in_url: 'https://git.example.com/sign-in',
      },
    ],
    hides: ({ host }) => host === 'git.example.com',
  }),
  'problem:empty': () => ({ hides: () => true }),
  'problem:fail': () => {
    throw failure('unavailable', "GitHub doesn't answer.")
  },
}

export function list(input: ListRequest): ListAnswer {
  const { kind, places, state, sort = 'updated', cursor } = input
  let search = input.search?.trim() ?? ''
  const word = Object.keys(BAD_DAYS).find((one) => search.includes(one))
  const bad: BadDay = word ? BAD_DAYS[word]() : {}
  if (word) search = search.replace(word, '')

  // "Everything" would be a whole service: without a place it is what is mine.
  const mine = input.mine ?? (places?.length ? undefined : 'any')
  const asked = sources.filter(
    ({ id }) => !input.sources?.length || input.sources.includes(id),
  )
  const wanted = Object.entries(input.filters ?? {})
    .filter(([, value]) => value !== undefined)
    .map(([name]) => name)
  const unsupported = new Set<string>()
  const able = asked.filter(({ filters }) => {
    const missing = wanted.filter((name) => !filters.includes(name))
    for (const name of missing) unsupported.add(name)
    return missing.length === 0
  })
  const hosts = new Set(able.map(({ host }) => host))

  const by = (item: Item) =>
    sort === 'updated' ? item.updated_at : item.created_at
  const place = (item: Item) => `${by(item)} ${item.id}`
  const turn = sort === 'oldest' ? 1 : -1
  const all = rows
    .filter(
      (item) =>
        item.kind === kind &&
        hosts.has(item.host) &&
        isIn(places, item) &&
        inState(item, state) &&
        (!mine || isMine[mine](item)) &&
        (input.view !== 'quiet' || item.updated_at < ago(7 * DAY)) &&
        passes(item, input.filters ?? {}) &&
        found(item, search) &&
        !bad.hides?.(item),
    )
    .sort((a, b) => (place(a) < place(b) ? -turn : turn))
  // After the last row that was read, not after so many: rows may move.
  const left = cursor
    ? all.filter(
        (item) =>
          (place(item) < cursor ? -turn : turn) > 0 && place(item) !== cursor,
      )
    : all
  const items = left.slice(0, Math.min(input.limit ?? 50, 100))
  const last = items.at(-1)
  return {
    items,
    next: last && items.length < left.length ? place(last) : null,
    total: all.length,
    problems: bad.problems ?? [],
    ...(unsupported.size > 0 ? { unsupported: [...unsupported] } : {}),
    read_at: bad.late?.since ?? new Date().toISOString(),
    ...(bad.late ? { late: bad.late } : {}),
    refresh_after_ms: 60_000,
  }
}
