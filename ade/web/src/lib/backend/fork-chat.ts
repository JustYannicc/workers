/**
 * `harness::fork`: a chat copied up to a finished reply into a chat of its
 * own. It goes on where the original was, in the same harness, project and
 * folder; nothing is sent and the original stays as it is.
 *
 * Refusals arrive as one JSON object with a `code` and a `message` that is
 * ready for the screen.
 */
import { errText } from '@/lib/errors'
import { DEFAULT_HARNESS_ID, type HarnessCapabilities } from '@/lib/harnesses'
import { getIiiClient } from '@/lib/iii-client'
import { newMessageId } from '@/lib/session-id'
import { setSessionDraft } from '@/lib/sessions/api'
import { parseProjectError } from './projects'

export const FORK_FUNCTION = 'harness::fork'

/**
 * Whether a copy of a chat can go on in its harness (`capabilities.fork`).
 * iii's own loop always could, also where the engine doesn't say so yet.
 */
export function harnessForks(
  harnessId: string,
  capabilities: HarnessCapabilities,
): boolean {
  return harnessId === DEFAULT_HARNESS_ID || capabilities.fork
}

/** The harness gives a large chat a minute to be copied. */
const WAIT_MS = 90_000

/**
 * Forks the chat and answers the copy's id. `entryId` is the reply it ends
 * with, by default the last finished one. A refusal rejects with the
 * harness's own sentence.
 */
export async function forkChat(
  sessionId: string,
  entryId?: string,
): Promise<string> {
  const client = await getIiiClient()
  const request = {
    session_id: sessionId,
    ...(entryId ? { entry_id: entryId } : {}),
    // One click makes one copy, also when its answer got lost.
    idempotency_key: newMessageId(),
  }
  const ask = async () => {
    const wait = { timeoutMs: WAIT_MS }
    type Copy = { session_id: string }
    return (await client.call<Copy>(FORK_FUNCTION, request, wait)).session_id
  }
  try {
    return await ask()
  } catch (error) {
    // The harness said no: asking again changes nothing.
    const refused = parseProjectError(error)?.message
    if (refused) throw new Error(refused)
  }
  try {
    return await ask()
  } catch (error) {
    throw new Error(parseProjectError(error)?.message ?? errText(error))
  }
}

/**
 * Parks the words behind `/fork` with the copy, for a reload and for other
 * windows; this one shows them already. Once: tried again later, it could
 * bring back words that were sent by then.
 */
export async function keepWords(copy: string, words: string): Promise<void> {
  await setSessionDraft(copy, words).catch(() => {})
}
