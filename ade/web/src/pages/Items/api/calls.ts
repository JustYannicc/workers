import { fetchFunctionsCatalog } from '@/lib/functions-catalog'
import { getIiiClient } from '@/lib/iii-client'
import type { ItemAction } from '../types'

export { gotNoAnswer, problemOf } from './failure'

const LIST = '::items::list'

/** The workers that offer lists, by the name in front of `::items::list`. */
export async function findItemWorkers(): Promise<string[]> {
  const functions = await fetchFunctionsCatalog({ fresh: true })
  return functions
    .filter(({ id }) => id.endsWith(LIST))
    .map(({ id }) => id.slice(0, -LIST.length))
    .sort()
}

/** The lists of each answer: a worker may leave out one that is empty. */
const LISTS = {
  sources: ['sources'],
  list: ['items', 'problems'],
  read: ['talk', 'can', 'unread', 'problems'],
  files: ['files', 'threads', 'problems'],
  file: [],
  choices: ['choices', 'problems'],
}

export async function callWorker<Answer>(
  worker: string,
  name: keyof typeof LISTS,
  input: object = {},
): Promise<Answer> {
  const client = await getIiiClient()
  const answer = await client.call<Answer>(
    `${worker}::items::${name}`,
    input as Record<string, unknown>,
  )
  const empty = Object.fromEntries(LISTS[name].map((list) => [list, []]))
  return { ...empty, ...answer }
}

/**
 * Does what an answer's `can` offers. Never repeated by itself: after a
 * failure the caller reads the item again and says what became of it.
 */
export async function runAction<Answer = unknown>(
  { function_id, input }: Pick<ItemAction, 'function_id' | 'input'>,
  extra: Record<string, unknown> = {},
): Promise<Answer> {
  const client = await getIiiClient()
  // The fixed part last: nothing filled in may change what it is about.
  return client.call<Answer>(function_id, { ...extra, ...input })
}
