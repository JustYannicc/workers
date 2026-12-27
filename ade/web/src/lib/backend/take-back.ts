import { getIiiClient } from '@/lib/iii-client'

// What the turns that "Edit from here" leaves did to files (`shell::turns::take-back`
// in the ide worker), asked first and taken back when the person says so.

/** One file, and what taking it back does to it. */
export interface LeftFile {
  path: string
  action: 'restore' | 'remove' | 'nothing' | 'leave'
  /** Why it stays, with `leave`. */
  reason?: string
  error?: string
  /** The person may have made the change, or a part of it, while the agent worked. */
  maybe_yours?: boolean
}

export interface LeftFiles {
  turnIds: string[]
  files: LeftFile[]
  /** The message went into a turn that ran already: what that did to files stays. */
  beganBefore: boolean
  /** Some of it is older than the history goes back. */
  older: boolean
}

interface TakeBackAnswer {
  files?: LeftFile[]
  incomplete_turns?: string[]
}

/** What going back before `entryId` could do to files. Changes nothing. */
export async function leftFiles(
  sessionId: string,
  entryId: string,
): Promise<LeftFiles> {
  const client = await getIiiClient()
  const turns = await client.call<{
    turn_ids: string[]
    began_before: boolean
  }>('harness::go-back::turns', { session_id: sessionId, entry_id: entryId })
  const turnIds = turns.turn_ids
  if (turnIds.length === 0) {
    return { turnIds, files: [], beganBefore: turns.began_before, older: false }
  }
  const answer = await client.call<TakeBackAnswer>(
    'shell::turns::take-back',
    { session_id: sessionId, turn_ids: turnIds },
    { timeoutMs: 60_000 },
  )
  return {
    turnIds,
    files: answer.files ?? [],
    beganBefore: turns.began_before,
    older: (answer.incomplete_turns ?? []).length > 0,
  }
}

/** Take `paths` back, and answer what happened to each. */
export async function takeBackFiles(
  sessionId: string,
  turnIds: string[],
  paths: string[],
): Promise<LeftFile[]> {
  const client = await getIiiClient()
  const answer = await client.call<TakeBackAnswer>(
    'shell::turns::take-back',
    { session_id: sessionId, turn_ids: turnIds, paths, apply: true },
    { timeoutMs: 120_000 },
  )
  return answer.files ?? []
}
