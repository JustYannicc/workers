import type {
  ChangedFile,
  ChoicesAnswer,
  ChoicesRequest,
  FileAnswer,
  FilesAnswer,
  Item,
  ItemAnswer,
} from '../types'
import { failure, ghost, people, renewer } from './basics.ts'
import { canDo } from './can.ts'
import { viewFile, withCan } from './can-talk.ts'
import { type CodeFile, MOST_LINES, patchOf } from './code.ts'
import { codeOf } from './code-sets.ts'
import { detailOf, rowOf, rows } from './state.ts'

interface FilesRequest {
  id: string
  /** The head the page shows. Fails with `head_moved` or `base_moved`. */
  head_sha?: string
  /** Only what this commit changes: without ticks, threads and comments. */
  commit?: string
  after?: string
  path?: string
  patches?: boolean
  fresh?: boolean
}

/** One side of a file; `old` is where the branch left its base. */
interface FileRequest {
  id: string
  /** Always the name it has now. */
  path: string
  head_sha: string
  side?: 'new' | 'old'
}

const now = () => new Date().toISOString()

/** The row with what only a look at the item itself tells. */
function whole(item: Item): Item {
  if (item.size || item.kind === 'issue') return item
  const files = codeOf(item)
  const sum = (field: 'additions' | 'deletions') =>
    files.reduce((all, file) => all + file[field], 0)
  return {
    ...item,
    size: {
      additions: sum('additions'),
      deletions: sum('deletions'),
      files: files.length,
    },
  }
}

export function answerOf(id: string, before?: string): ItemAnswer {
  const item = rowOf(id)
  const detail = detailOf(item)
  const at = before === undefined ? detail.older.length : Number(before)
  const talk = detail.older[at] ?? detail.talk
  const isPull = item.kind === 'pull_request'
  return {
    item: whole(item),
    body: detail.body,
    talk: talk.map((entry) => withCan(item, detail, entry)),
    ...(at > 0 ? { earlier: String(at - 1) } : {}),
    ...(isPull && !detail.unread.includes('checks')
      ? { checks: detail.checks }
      : {}),
    ...(detail.approvals ? { approvals: detail.approvals } : {}),
    ...(isPull ? { reviewers: detail.reviewers } : {}),
    ties: detail.ties.map(({ relation, id: other }) => {
      const { kind, label, url, title, state } = rowOf(other)
      return { relation, item: { id: other, kind, label, url, title, state } }
    }),
    can: canDo(item, detail),
    unread: detail.unread,
    ...(detail.more ? { more: detail.more } : {}),
    ...(detail.milestone ? { milestone: detail.milestone } : {}),
    problems: detail.late ? [detail.late.problem] : [],
    read_at: detail.late?.since ?? now(),
    ...(detail.late ? { late: detail.late } : {}),
    refresh_after_ms: 60_000,
  }
}

/** Reading an item is what makes a page know its branch. */
export function read({ id, before }: { id: string; before?: string }) {
  const item = rowOf(id)
  detailOf(item).seenBase = item.branch?.base
  return answerOf(id, before)
}

/** Refuses what was asked for a commit or a base that is not the newest. */
export function sameHead(item: Item, head?: string | null) {
  if (head && head !== item.branch?.head_sha)
    throw failure(
      'head_moved',
      'Somebody pushed. This is no longer the newest commit.',
    )
  const seen = detailOf(item).seenBase
  if (head && seen && seen !== item.branch?.base)
    throw failure('base_moved', `It goes into ${item.branch?.base} now.`)
}

/** Which diff of a commit it is. Only one of the two hosts has several. */
export const versionOf = ({ host, branch }: Item) =>
  host === 'github.com' ? undefined : branch?.base_sha?.slice(0, 8)

const FILES_IN_A_PART = 100

/** Which commit changed a file: they take turns. */
function byCommit(item: Item, commit: string): CodeFile[] {
  const { older, talk } = detailOf(item)
  const commits = [...older.flat(), ...talk]
    .filter(({ kind }) => kind === 'commit')
    .map(({ id }) => id.slice('commit:'.length))
  const at = commits.indexOf(commit)
  if (at < 0) throw failure('not_found', 'This commit is not part of it.')
  return codeOf(item).filter((_, n) => n % commits.length === at)
}

export function files(input: FilesRequest): FilesAnswer {
  const { commit, after, path } = input
  const item = rowOf(input.id)
  const [offset, seenHead, seenBase] = after?.split(' ') ?? ['0']
  sameHead(item, seenHead ?? input.head_sha)
  if (seenBase && seenBase !== item.branch?.base)
    throw failure('base_moved', `It goes into ${item.branch?.base} now.`)

  const start = Number(offset)
  const detail = detailOf(item)
  const threads = [...detail.older.flat(), ...detail.talk].filter(
    ({ kind, on }) => kind === 'thread' && (!path || on?.path === path),
  )
  const all = commit
    ? byCommit(item, commit)
    : codeOf(item).filter((file) => !path || file.path === path)
  const shown = all.slice(start, start + FILES_IN_A_PART)
  const end = start + shown.length
  const version = versionOf(item)
  return {
    head_sha: item.branch?.head_sha ?? '',
    ...(version ? { version } : {}),
    files: shown.map((file): ChangedFile => {
      const { additions, deletions, was, old, new: text } = file
      const tooBig = !path && additions + deletions > MOST_LINES
      const patch = (input.patches || path) && !tooBig ? patchOf(file) : null
      const has = threads.filter(
        ({ on, resolved }) => on?.path === file.path && !resolved,
      )
      return {
        path: file.path,
        ...(was ? { was } : {}),
        status: was
          ? 'renamed'
          : (file.picture ??
            (old === undefined
              ? 'added'
              : text === undefined
                ? 'removed'
                : 'modified')),
        additions,
        deletions,
        ...(patch ? { patch } : {}),
        ...(tooBig
          ? { no_patch: 'too_big' as const }
          : file.picture || old === text
            ? { no_patch: 'none' as const }
            : {}),
        ...(commit
          ? {}
          : {
              viewed: file.viewed ?? false,
              ...(file.changed_since ? { changed_since: true } : {}),
              open_threads: has.length,
              ...(detail.archived
                ? {}
                : { can: [viewFile(item.id, file.path)] }),
            }),
      }
    }),
    total: all.length,
    ...(end < all.length
      ? { next: `${end} ${item.branch?.head_sha} ${item.branch?.base}` }
      : {}),
    threads:
      commit || start > 0
        ? []
        : threads.map((entry) => withCan(item, detail, entry)),
    ...(detail.more && !commit ? { more_threads: detail.more } : {}),
    problems: [],
    read_at: now(),
    refresh_after_ms: 60_000,
  }
}

export function file(input: FileRequest): FileAnswer {
  const item = rowOf(input.id)
  sameHead(item, input.head_sha)
  const code = codeOf(item).find(({ path }) => path === input.path)
  if (!code) throw failure('not_found', 'This file is not part of it.')
  if (code.picture)
    return code.picture === 'added' && input.side === 'old'
      ? { kind: 'missing' }
      : { kind: 'binary', size: 48_213, executable: false }
  const text = input.side === 'old' ? code.old : code.new
  if (text === undefined) return { kind: 'missing' }
  return { kind: 'text', text, size: text.length, executable: false }
}

const MOST_CHOICES = 50
export const MILESTONES = [
  { id: '1', name: 'Winter plan' },
  { id: '2', name: 'Summer plan' },
  { id: '3', name: 'Some day' },
]

export function choices(input: ChoicesRequest): ChoicesAnswer {
  const { field, places, id, search = '' } = input
  const item = id ? rowOf(id) : undefined
  const near = rows.filter((row) =>
    item
      ? row.host === item.host
      : row.kind === input.kind &&
        (!places?.length || places.includes(row.scope)),
  )
  const hosts = new Set(near.map(({ host }) => host))
  const everybody = [...hosts].flatMap((host) => people[host])
  const all = {
    label: () => {
      const labels = near.flatMap((row) => row.labels ?? [])
      return [...new Map(labels.map((one) => [one.name, one])).values()].map(
        ({ name, color }) => ({ id: name, name, ...(color ? { color } : {}) }),
      )
    },
    milestone: () => MILESTONES,
    author: () => everybody,
    // A deleted account and an app can write, but nobody can ask them.
    assignee: () => everybody.filter(isThere),
    reviewer: () =>
      everybody.filter((one) => isThere(one) && one.id !== item?.author?.id),
  }[field]()
  const word = search.toLowerCase()
  const fitting = all.filter(
    (one) =>
      one.name.toLowerCase().includes(word) ||
      one.id.toLowerCase().includes(word),
  )
  const more = fitting.length > MOST_CHOICES || (!id && !places?.length)
  return {
    choices: fitting.slice(0, MOST_CHOICES),
    ...(more ? { more: true } : {}),
    problems: [],
  }
}
const isThere = ({ id }: { id: string }) => id !== ghost.id && id !== renewer.id
