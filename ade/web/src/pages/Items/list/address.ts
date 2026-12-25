import type { WorkerSource } from '../api/queries'
import type { ItemKind, ItemRow } from '../types'

/** What the page has open; without a row it was never in the list. */
export interface OpenItem {
  worker: string
  id: string
  row?: ItemRow
}

/** Where a number stands in an address: GitLab's have `/-/`, GitHub's not. */
const PATHS: readonly [RegExp, ItemKind][] = [
  [/^\/(.+?)\/-\/merge_requests\/(\d+)(?=\/|$)/, 'pull_request'],
  [/^\/(.+?)\/-\/(?:issues|work_items)\/(\d+)(?=\/|$)/, 'issue'],
  [/^\/([^/]+\/[^/]+)\/pull\/(\d+)(?=\/|$)/, 'pull_request'],
  [/^\/([^/]+\/[^/]+)\/issues\/(\d+)(?=\/|$)/, 'issue'],
]

/** The item an address means, when somebody is signed in at its host. */
export function itemAt(
  text: string,
  sources: readonly WorkerSource[],
): OpenItem | null {
  if (!URL.canParse(text.trim())) return null
  const url = new URL(text.trim())
  const source = sources.find(
    ({ host, problem }) => host.toLowerCase() === url.host && !problem,
  )
  if (!source) return null
  for (const [path, kind] of PATHS) {
    const found = path.exec(url.pathname)
    if (!found || !source.kinds.includes(kind)) continue
    const [, scope, key] = found
    return {
      worker: source.worker,
      id: `${kind}:${url.host}/${scope}#${key}`.toLowerCase(),
    }
  }
  return null
}
