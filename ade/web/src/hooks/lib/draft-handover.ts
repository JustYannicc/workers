/**
 * What a chat has unsent, passed from one browser window to another. Only one
 * window at a time holds a chat's draft: the one that lets go saves it with
 * the session and forgets its copy, the one that takes over reads it there.
 */

import {
  type DraftAttachmentStore,
  draftAttachmentIds,
  draftAttachmentsFromMeta,
  hasUnstoredDraftAttachments,
} from '@/lib/attachments/draft-attachments'
import { getSession, setSessionDraft } from '@/lib/sessions/api'
import type { Conversation } from '@/types/chat'
import type { PendingDraft, SavedDraft } from '../use-conversations'

/** Words and stored files of a draft that may not have reached the session. */
export type UnsavedDraft = Omit<PendingDraft, 'id'>

export interface DraftHandover {
  /**
   * Save what is unsent in `id` now and forget the copy here. Throws, and
   * keeps the copy, when it could not be saved. Resolves to whether there was
   * anything the session did not have yet.
   */
  handOverDraft: (id: string) => Promise<boolean>
  /**
   * Show what `id` holds unsent, as the session has it: another window let it
   * go. `unsaved` is what that window was still saving as it closed. What was
   * typed here meanwhile stays.
   */
  takeBackDraft: (id: string, unsaved?: UnsavedDraft) => Promise<void>
  /** What a window that closes now might not get saved any more. */
  unsavedDraft: (id: string) => UnsavedDraft | null
}

/** The store's own state (`use-conversations`), by conversation id. */
export interface DraftHandoverStore {
  /** Drafts live on a server; without one there is no other window to reach. */
  shared: boolean
  conversation: (id: string) => Conversation | undefined
  patch: (id: string, patch: (c: Conversation) => Conversation) => void
  texts: Map<string, string>
  attachments: DraftAttachmentStore
  lastSaved: Map<string, SavedDraft>
  /** Uploads and saves still under way. */
  uploads: ReadonlyMap<string, Promise<void>>
  saves: ReadonlyMap<string, Promise<void>>
  /** Start the save that waits for the person to stop typing. */
  flush: () => void
  isSaved: (saved: SavedDraft | undefined, draft: PendingDraft) => boolean
}

/** A window that just opened has its list of chats on the way. */
const LIST_WAIT_MS = 5_000
const LIST_CHECK_MS = 50

export function createDraftHandover(store: DraftHandoverStore): DraftHandover {
  const { texts, attachments, lastSaved } = store

  const unsavedDraft = (id: string): UnsavedDraft | null => {
    const text = texts.get(id)
    const chips = attachments.get(id)
    if (text === undefined && chips === undefined) return null
    const draft: UnsavedDraft = {
      text: text ?? store.conversation(id)?.draftText ?? '',
      ...(chips ? { attachmentIds: draftAttachmentIds(chips) } : {}),
    }
    return store.isSaved(lastSaved.get(id), { id, ...draft }) ? null : draft
  }

  const save = async (id: string, draft: UnsavedDraft) => {
    await setSessionDraft(id, draft.text || null, draft.attachmentIds)
    lastSaved.set(id, draft)
  }

  const forget = (id: string) => {
    texts.delete(id)
    attachments.delete(id)
    lastSaved.delete(id)
  }

  const handOverDraft = async (id: string) => {
    if (store.conversation(id)?.draft) throw new Error('Send a message first.')
    if (!store.shared) return false
    const had = unsavedDraft(id) !== null || store.uploads.has(id)
    await store.uploads.get(id)
    store.flush()
    await store.saves.get(id)
    if (hasUnstoredDraftAttachments(attachments.get(id) ?? []))
      throw new Error('A file in your message could not be stored.')
    // A save that failed says so here: the one above only logs it.
    const left = unsavedDraft(id)
    if (left) await save(id, left)
    forget(id)
    store.patch(id, (c) => ({
      ...c,
      draftText: undefined,
      draftAttachments: undefined,
    }))
    return had
  }

  const takeBackDraft = async (id: string, unsaved?: UnsavedDraft) => {
    if (!store.shared) return
    for (
      const until = Date.now() + LIST_WAIT_MS;
      !store.conversation(id) && Date.now() < until;
    )
      await new Promise((resolve) => setTimeout(resolve, LIST_CHECK_MS))
    if (!store.conversation(id) || unsavedDraft(id)) return
    forget(id)
    if (unsaved) {
      try {
        await save(id, unsaved)
      } catch {
        // The words are here at least; the next key pressed saves them.
        texts.set(id, unsaved.text)
        store.patch(id, (c) => ({ ...c, draftText: unsaved.text || undefined }))
        return
      }
    }
    const meta = await getSession(id)
    if (!meta || unsavedDraft(id)) return
    const text = typeof meta.draft === 'string' ? meta.draft : ''
    const chips = draftAttachmentsFromMeta(meta)
    lastSaved.set(id, { text, attachmentIds: draftAttachmentIds(chips ?? []) })
    store.patch(id, (c) => ({
      ...c,
      draftText: text || undefined,
      draftAttachments: chips,
    }))
  }

  return { handOverDraft, takeBackDraft, unsavedDraft }
}
