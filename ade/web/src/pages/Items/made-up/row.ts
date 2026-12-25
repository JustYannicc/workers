import type { CheckCounts, Item, ItemKind, Person } from '../types'
import { ago, type Place } from './basics.ts'

/** Forty characters like a commit's, always the same for the same text. */
export function sha(text: string): string {
  let out = ''
  for (let part = 0; out.length < 40; part += 1) {
    let hash = 2166136261 ^ part
    for (const char of text)
      hash = Math.imul(hash ^ (char.codePointAt(0) ?? 0), 16777619)
    out += (hash >>> 0).toString(16).padStart(8, '0')
  }
  return out
}

export const checks = (
  passed: number,
  failed = 0,
  running = 0,
  waiting?: number,
): CheckCounts => ({
  total: passed + failed + running,
  passed,
  failed,
  running,
  ...(waiting ? { waiting } : {}),
})

const row = (
  kind: ItemKind,
  place: Place,
  key: number,
  title: string,
  author: Person,
  [updated, created]: [updated: number, created: number],
): Item => ({
  id: `${kind}:${place.host}/${place.scope}#${key}`.toLowerCase(),
  kind,
  provider: place.provider,
  host: place.host,
  scope: place.scope,
  key: String(key),
  label: `#${key}`,
  url: `https://${place.host}/${place.scope}/${kind === 'issue' ? 'issues' : 'pull'}/${key}`,
  title,
  state: { category: 'open' },
  author,
  created_at: ago(created),
  updated_at: ago(updated),
  ...(place.private ? { private: true } : {}),
})

const branchName = (title: string, key: number) =>
  title
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-|-$/g, '')
    .slice(0, 32) || `change-${key}`

/** `ages` in minutes: last touched, opened. */
export function pull(
  place: Place,
  key: number,
  title: string,
  author: Person,
  ages: [updated: number, created: number],
  more: Partial<Item> & { head?: string; base?: string } = {},
): Item {
  const { head, base, ...rest } = more
  const item = row('pull_request', place, key, title, author, ages)
  return {
    ...item,
    branch: {
      head: head ?? branchName(title, key),
      base: base ?? place.base,
      head_sha: sha(item.id),
      base_sha: sha(`${place.scope} ${base ?? place.base}`),
    },
    ...rest,
  }
}

export const issue = (
  place: Place,
  key: number,
  title: string,
  author: Person,
  ages: [updated: number, created: number],
  more: Partial<Item> = {},
): Item => ({ ...row('issue', place, key, title, author, ages), ...more })

export const size = (additions: number, deletions: number, files: number) => ({
  additions,
  deletions,
  files,
})
export const draft = { state: { category: 'draft' as const } }
export const merged = { state: { category: 'merged' as const } }
export const closed = { state: { category: 'closed' as const } }

export const ready = { state: 'ready' as const }
export const conflict = { state: 'conflict' as const, name: 'dirty' }
export const blocked = { state: 'blocked' as const, name: 'blocked' }
export const waiting = { state: 'waiting' as const, name: 'queued' }
export const unknown = { state: 'unknown' as const }

export const approved = { state: 'approved' as const, left: 0 }
export const refused = { state: 'changes_requested' as const, left: 1 }
export const needsReview = { state: 'waiting' as const, left: 1 }
export const asksMe = { state: 'waiting' as const, left: 1, wants_me: true }
