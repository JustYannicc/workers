import type { LinkedItem, LinkedItemCategory } from '@/lib/linked-items'
import { linkedItemBadges } from './LinkedItemBadges'

/* Linked items and their badges, for the tests of the badges and their lists. */

export function LinkedItemBadges({ items }: { items: LinkedItem[] }) {
  const { pullRequests, issues } = linkedItemBadges(items)
  return (
    <>
      {pullRequests}
      {issues}
    </>
  )
}

export function pr(
  number: number,
  category?: LinkedItemCategory,
  extra: Partial<LinkedItem> = {},
): LinkedItem {
  const [host, path] =
    extra.provider === 'gitlab'
      ? ['gitlab.com', '-/merge_requests']
      : ['github.com', 'pull']
  return {
    id: `pull_request:${host}/acme/shop#${number}`,
    kind: 'pull_request',
    provider: 'github',
    host,
    scope: 'acme/shop',
    key: String(number),
    label: `#${number}`,
    url: `https://${host}/acme/shop/${path}/${number}`,
    title: `Change ${number}`,
    state: category && { category },
    ...extra,
  }
}

export function issue(
  key: string,
  extra: Partial<LinkedItem> = {},
): LinkedItem {
  return {
    id: `issue:acme.atlassian.net/shop#${key}`,
    kind: 'issue',
    provider: 'jira',
    host: 'acme.atlassian.net',
    scope: 'SHOP',
    key,
    label: key,
    url: `https://acme.atlassian.net/browse/${key}`,
    title: `Ticket ${key}`,
    ...extra,
  }
}

export const inStack = (position: number | undefined, of = 3) => ({
  stack: { id: 's1', size: of, position },
})
