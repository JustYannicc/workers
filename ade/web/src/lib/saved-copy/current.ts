import { getIiiClient } from '../iii-client'
import { openSavedCopy, type SavedCopy } from './store'

let opened: { id: string; copy: SavedCopy } | null = null

/**
 * The copy of the engine this page is on, as soon as the ADE worker has said
 * which one that is: before the engine's own connection stands. `null` where
 * nobody can say it, and nothing is kept then.
 */
export async function currentSavedCopy(): Promise<SavedCopy | null> {
  const id = await getIiiClient().then(
    (client) => client.connection.copyId,
    () => undefined,
  )
  if (!id) return null
  if (opened?.id !== id) opened = { id, copy: openSavedCopy(id) }
  return opened.copy
}

/** A deleted chat leaves the copy at once, for every open tab. */
export function forgetSavedChats(sessionIds: readonly string[]): void {
  void currentSavedCopy().then((copy) =>
    copy?.deleteChats(sessionIds, Date.now()),
  )
}
