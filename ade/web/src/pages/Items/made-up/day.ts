/**
 * A made-up day in made-up repositories: what a worker would answer, without
 * a worker. `madeUp` has the seven names of the format and every function
 * `can` names. Nothing here is a real person, place or address.
 *
 * To see a bad day, search for `problem:limit`, `problem:place`,
 * `problem:signed-out`, `problem:fail` or `problem:empty`. A comment `/push`
 * lets somebody else push, `/base` moves the base branch, `/fail` times out.
 */
import type { FilesAnswer } from '../types'
import { list, sources } from './list.ts'
import { answerOf, choices, file, files, read } from './read.ts'
import { rows } from './state.ts'
import { writes } from './writes.ts'

export { answerOf, rows }

/** The first part of its files, with their patches. */
export const filesOf = (id: string): FilesAnswer => files({ id, patches: true })

// biome-ignore lint/suspicious/noExplicitAny: each function has its own input
export const madeUp: Record<string, (input: any) => unknown> = {
  sources: () => ({ sources }),
  list,
  read,
  files,
  file,
  choices,
  ...writes,
}
