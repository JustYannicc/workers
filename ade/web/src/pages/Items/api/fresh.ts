import type { QueryClient, QueryKey } from '@tanstack/react-query'
import { hashKey } from '@tanstack/react-query'

/** The readings somebody asked for by hand, until they start. */
const wanted = new Set<string>()

/**
 * Whether this reading asks the service itself. A worker otherwise answers
 * with what it read a moment ago.
 */
export const takeFresh = (key: QueryKey): { fresh?: true } =>
  wanted.delete(hashKey(key)) ? { fresh: true } : {}

/** The next reading of this one asks the service. */
export const wantFresh = (queryHash: string) => wanted.add(queryHash)

/** Reads again what is on the screen under a key, from the service itself. */
export async function lookAgain(
  queries: QueryClient,
  queryKey: QueryKey,
): Promise<void> {
  for (const query of queries
    .getQueryCache()
    .findAll({ queryKey, type: 'active' }))
    wantFresh(query.queryHash)
  await queries.invalidateQueries({ queryKey })
}
