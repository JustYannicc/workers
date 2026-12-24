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

/**
 * Forks the chat and answers the copy's id. `entryId` is the reply it ends
 * with, by default the last finished one; `draft` waits in the copy's
 * composer, unsent. A refusal rejects with the harness's own sentence.
 */
export async function forkChat(
  sessionId: string,
  { entryId, draft }: { entryId?: string; draft?: string } = {},
): Promise<string> {
  const client = await getIiiClient()
  const request = {
    session_id: sessionId,
    ...(entryId ? { entry_id: entryId } : {}),
    // One click makes one copy, also when its answer got lost.
    idempotency_key: newMessageId(),
  }
  const ask = () => client.call<{ session_id: string }>(FORK_FUNCTION, request)
  let copy: string
  try {
    copy = (await ask()).session_id
  } catch (error) {
    // The harness said no: asking again changes nothing.
    const refused = parseProjectError(error)?.message
    if (refused) throw new Error(refused)
    try {
      copy = (await ask()).session_id
    } catch (again) {
      throw new Error(parseProjectError(again)?.message ?? errText(again))
    }
  }
  if (draft) {
    // The caller keeps the words as well, so a copy without them loses none.
    await setSessionDraft(copy, draft).catch(() => {})
  }
  return copy
}
