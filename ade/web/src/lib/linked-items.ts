/**
 * What a chat is linked to (`harness::link`): pull requests, issues, tickets,
 * or anything a worker names. The links are in the session's metadata
 * (`linked_items`), so a chat's row and its panel read them from the
 * conversation they already have; writing goes through the harness, which
 * keeps two writers from losing each other's link.
 */
import type { PullRequestRef } from '@/lib/chat-aside'
import { getIiiClient } from '@/lib/iii-client'
import type { Conversation } from '@/types/chat'

export const LINKED_ITEMS_KEY = 'linked_items'
export const LINK_FUNCTION_ID = 'harness::link'
export const UNLINK_FUNCTION_ID = 'harness::unlink'

const STATES = ['open', 'draft', 'merged', 'closed'] as const
export type LinkedItemCategory = (typeof STATES)[number]

export interface LinkedItem {
  /** `kind:host/scope#key`, lower case. */
  id: string
  /** `pull_request`, `issue`, or a worker's own word. */
  kind: string
  /** `github`, `gitlab`, `jira`, `linear`, `kanban`… */
  provider: string
  host: string
  scope: string
  key: string
  /** The key as people write it: `#482`, `!12`, `SHOP-7`. */
  label: string
  url?: string
  title?: string
  state?: { category: LinkedItemCategory; name?: string }
  /** The stack a pull request is part of. */
  stack?: LinkedItemStack
}

export interface LinkedItemStack {
  /** The same for every pull request of the stack. */
  id: string
  /** How many pull requests it has, linked to this chat or not. */
  size: number
  /** 1 is the lowest, the one that merges first. */
  position?: number
}

const text = (value: unknown): string | undefined =>
  typeof value === 'string' && value ? value : undefined

const count = (value: unknown): number | undefined =>
  Number.isSafeInteger(value) && Number(value) > 0 ? Number(value) : undefined

function parseStack(raw: unknown): LinkedItemStack | undefined {
  const { id, size, position } = (raw ?? {}) as Record<string, unknown>
  const name = text(id)
  const total = count(size)
  return name && total
    ? { id: name, size: total, position: count(position) }
    : undefined
}

function parseItem(raw: unknown): LinkedItem | null {
  if (!raw || typeof raw !== 'object') return null
  const item = raw as Record<string, unknown>
  const id = text(item.id)
  const kind = text(item.kind)
  const key = text(item.key)
  if (!id || !kind || !key) return null
  const url = text(item.url)
  const state = (item.state ?? {}) as Record<string, unknown>
  const category = STATES.find((known) => known === state.category)
  return {
    id,
    kind,
    key,
    provider: text(item.provider) ?? '',
    host: text(item.host) ?? '',
    scope: text(item.scope) ?? '',
    label: text(item.label) ?? key,
    // Metadata is anybody's to write: only a web page is ever opened.
    url: url && /^https?:\/\//i.test(url) ? url : undefined,
    title: text(item.title),
    state: category && { category, name: text(state.name) },
    stack: parseStack(item.stack),
  }
}

/** The chat's linked items, in the order they were linked. */
export function linkedItems(
  conversation: Pick<Conversation, 'sessionMetadata'> | null | undefined,
): LinkedItem[] {
  const list = conversation?.sessionMetadata?.[LINKED_ITEMS_KEY]
  return Array.isArray(list)
    ? list.map(parseItem).filter((item) => item !== null)
    : []
}

export const isPullRequest = (item: LinkedItem) => item.kind === 'pull_request'

/** Whether an address is the item's own page or one below it (its files tab). */
export function isPageOf(item: LinkedItem, address: string): boolean {
  const own = item.url?.toLowerCase()
  const other = address.toLowerCase()
  return own
    ? other.startsWith(own) && /^(?:$|[/?#])/.test(other.slice(own.length))
    : false
}

/** The pull request `gh` can read, when the item is one on github.com. */
export function githubPullRequest(item: LinkedItem): PullRequestRef | null {
  const number = Number(item.key)
  return isPullRequest(item) &&
    item.host === 'github.com' &&
    item.url &&
    Number.isSafeInteger(number)
    ? { repo: item.scope.toLowerCase(), number, url: item.url }
    : null
}

/** The id `harness::link` gives a pull request on github.com. */
export function githubPullRequestId(pr: { repo: string; number: number }) {
  return `pull_request:github.com/${pr.repo.toLowerCase()}#${pr.number}`
}

/**
 * The address typed text names: an address as it is, and `482` or `#482` as
 * that pull request of the folder's own GitHub repository.
 */
export function linkAddress(typed: string, repo: string | null): string | null {
  const value = typed.trim()
  if (/^https?:\/\/\S+$/i.test(value)) return value
  const number = /^#?([1-9]\d*)$/.exec(value)?.[1]
  return number && repo ? `https://github.com/${repo}/pull/${number}` : null
}

export async function linkItem(sessionId: string, url: string): Promise<void> {
  const client = await getIiiClient()
  await client.call(LINK_FUNCTION_ID, {
    session_id: sessionId,
    items: [{ url }],
  })
}

export async function unlinkItem(sessionId: string, id: string): Promise<void> {
  const client = await getIiiClient()
  await client.call(UNLINK_FUNCTION_ID, { session_id: sessionId, items: [id] })
}

/** An engine's error as a person reads it: without its `code: ` prefixes. */
export function linkErrorText(error: unknown): string {
  const message = error instanceof Error ? error.message : String(error)
  return message.replace(/^.*?harness\/\w+: /, '')
}
