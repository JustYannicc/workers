import { bootEngineId } from '../engine-storage'
import { HOME_ENGINE_ID } from '../engines'
import { engineWsOverride } from '../iii-client'
import { isSavedCopyOn } from './setting'
import { forgetSavedCopy, openSavedCopy, type SavedCopy } from './store'

let asked: Promise<string | null> | null = null
let shown: string | null = null
let opened: { id: string; copy: SavedCopy } | null = null

/** The ADE worker's id for the engine behind it (`ade/src/copy_id.rs`). */
async function askId(): Promise<string | null> {
  try {
    // A saved engine and a build with an engine of its own are not the one
    // this ADE worker speaks for.
    if (bootEngineId() !== HOME_ENGINE_ID || engineWsOverride()) return null
    const response = await fetch(new URL('./copy-id', window.location.href), {
      cache: 'no-store',
      signal: AbortSignal.timeout(10_000),
    })
    // An older ADE worker doesn't know the address.
    if (!response.ok) return null
    const { id } = (await response.json()) as { id?: unknown }
    return typeof id === 'string' && id ? id : null
  } catch {
    return null
  }
}

/**
 * The copy of the engine this page is on, as soon as the ADE worker has said
 * which one that is: before the engine itself has answered. `null` where
 * nobody can say it or the person turned it off: nothing is kept then.
 */
export async function currentSavedCopy(): Promise<SavedCopy | null> {
  if (!isSavedCopyOn()) return null
  asked ??= askId()
  const question = asked
  const id = await question
  // Asked again next time: the worker may just not be up yet.
  if (!id && asked === question) asked = null
  // The setting may have changed while the worker answered.
  if (!id || !isSavedCopyOn()) return null
  // Another project took over the address under this open page, which now holds
  // chats of both: it saves and shows nothing more.
  shown ??= id
  if (shown !== id) return null
  if (opened?.id !== id) opened = { id, copy: openSavedCopy(id) }
  return opened.copy
}

/** The connection was lost: whoever answers next may be somebody else. */
export function savedCopyMayHaveChanged(): void {
  asked = null
}

/** Run `write` on the copy. Turned off meanwhile, nothing of it stays. */
export async function writeSavedCopy(
  write: (copy: SavedCopy) => Promise<void>,
): Promise<void> {
  const copy = await currentSavedCopy()
  if (!copy) return
  await write(copy)
  if (!isSavedCopyOn()) await forgetSavedCopy()
}

/** A deleted chat leaves the copy at once, for every open tab. */
export function forgetSavedChats(sessionIds: readonly string[]): void {
  void writeSavedCopy((copy) => copy.deleteChats(sessionIds, Date.now()))
}

/** Off, but still there: turned off while another tab was writing. */
export function tidySavedCopy(): void {
  if (!isSavedCopyOn()) void forgetSavedCopy()
}

/** Tests: a page that was just opened. */
export function resetSavedCopyForTests(): void {
  asked = null
  shown = null
  opened = null
}
