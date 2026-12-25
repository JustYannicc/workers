/**
 * What a chat has unsent, passed from one browser window to another. Only one
 * window at a time holds a chat's draft, and only that one writes it: the one
 * that lets go saves its words with the session, or sends them along when
 * another window has the chat already. Where two windows wrote something
 * different, both are kept.
 */

import {
  type DraftAttachmentStore,
  draftAttachmentsFromMeta,
  hasUnstoredDraftAttachments,
} from '@/lib/attachments/draft-attachments'
import {
  LIST_CHECK_MS,
  LIST_WAIT_MS,
  SEND_WAIT_MS,
} from '@/lib/chat-window-times'
import { getSession, setSessionDraft } from '@/lib/sessions/api'
import type { Attachment, Conversation } from '@/types/chat'
import type { PendingDraft, SavedDraft } from '../use-conversations'
import {
  type Draft,
  filesOf,
  idsOf,
  joinDrafts,
  relevantDrafts,
  type StoredFile,
  sameIds,
  storedFiles,
  type UnsavedDraft,
} from './draft-join'

export type { UnsavedDraft }

/** What a window had that the one with the chat has to know about. */
export interface PassedOn {
  /** The session's draft may have changed, or there are words to add to it. */
  changed: boolean
  unsaved?: UnsavedDraft
}

export interface DraftHandover {
  /**
   * Save what is unsent in `id` and forget the copy here, once nothing is on
   * its way out of the composer any more. Throws, and keeps the copy, when
   * that takes too long or it could not be saved. `taken` is asked right
   * before saving: another window has the chat by now, so nothing is saved
   * over what it wrote and the words are the answer.
   */
  handOverDraft: (id: string, taken?: () => boolean) => Promise<PassedOn | null>
  /**
   * The same for a chat another window already has: nothing is saved here,
   * the words are the answer. Rejects only while something is still under way.
   */
  passOnDraft: (id: string) => Promise<PassedOn>
  /**
   * Show what `id` holds unsent, as the session has it: another window let it
   * go. `unsaved` is what that window had not saved. What was typed here
   * stays as well.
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
  /** What the session is known to hold; no entry when nobody knows. */
  lastSaved: Map<string, SavedDraft>
  /** What it may hold instead: saves that were sent and not confirmed. */
  sent: Map<string, SavedDraft[]>
  /** The draft as it was when the first word or file was changed here. */
  read: Map<string, SavedDraft>
  /** Resolves once no message is on its way out; `false` when that takes `ms`. */
  sendsSettled: (id: string, ms: number) => Promise<boolean>
  /** Uploads and saves still under way. */
  uploads: ReadonlyMap<string, Promise<void>>
  saves: ReadonlyMap<string, Promise<void>>
  /** Start the save that waits for the person to stop typing. */
  flush: () => void
  /** Drop that save instead. */
  cancel: (id: string) => void
  isSaved: (saved: SavedDraft | undefined, draft: PendingDraft) => boolean
}

const STILL_SENDING = 'A message is still being sent.'
const STILL_STORING = 'A file is still being stored.'
const STILL_SAVING = 'The draft is still being saved.'
/** Unconfirmed saves remembered per chat, while the server is away for long. */
const MAX_SENT = 10

/**
 * Save a draft and keep the books on it. While the call runs, and for good
 * when it fails, the session may hold either version: a call that timed out
 * can still land.
 */
export async function saveDraft(
  { lastSaved, sent }: Pick<DraftHandoverStore, 'lastSaved' | 'sent'>,
  id: string,
  { text, attachmentIds }: SavedDraft,
): Promise<void> {
  const before = lastSaved.get(id)
  const next: SavedDraft = {
    text,
    // A text-only save leaves the server's list as it was.
    attachmentIds: attachmentIds ?? before?.attachmentIds,
  }
  const others = sent.get(id) ?? []
  sent.set(id, [...others, next].slice(-MAX_SENT))
  try {
    await setSessionDraft(id, text || null, attachmentIds)
  } catch (error) {
    lastSaved.delete(id)
    if (before) sent.set(id, [...others, before, next].slice(-MAX_SENT))
    throw error
  }
  lastSaved.set(id, next)
  sent.delete(id)
}

export function createDraftHandover(store: DraftHandoverStore): DraftHandover {
  const { texts, attachments, lastSaved, sent, read } = store
  /** Another window's words, until they are saved or shown here. */
  const inHand = new Map<string, UnsavedDraft>()
  const running = new Map<string, Promise<unknown>>()

  /** One hand-over of a chat after the other; `after` says one came before. */
  const inTurn = <T>(id: string, work: (after: boolean) => Promise<T>) => {
    const before = running.get(id)
    const run = (before ?? Promise.resolve()).then(
      () => work(before !== undefined),
      () => work(true),
    )
    running.set(id, run)
    const done = () => {
      if (running.get(id) === run) running.delete(id)
    }
    run.then(done, done)
    return run
  }

  /** What was written here, saved or not; `null` if it was only looked at. */
  const mineOf = (id: string): UnsavedDraft | null => {
    const text = texts.get(id)
    const chips = attachments.get(id)
    const saved = lastSaved.get(id)
    if (text === undefined && (!chips || saved?.read)) return null
    const seen = store.conversation(id)?.draftText ?? ''
    const bases = [read.get(id) ?? { text: seen }, ...(sent.get(id) ?? [])]
    if (saved) bases.push(saved)
    // The same all the way: nobody changed them here.
    const files = chips && storedFiles(chips)
    const untouched =
      files &&
      filesOf(bases).length > 0 &&
      filesOf(bases).every((ids) => sameIds(ids, idsOf(files)))
    return {
      ...(text === undefined ? {} : { text }),
      ...(files && !untouched ? { files } : {}),
      bases: bases.map(({ text, attachmentIds }) => ({
        text,
        ...(attachmentIds ? { attachmentIds } : {}),
      })),
      ...(isSaved(id, text, files) ? { saved: true } : {}),
    }
  }

  /** While a save runs, or got lost, nobody can say so. */
  const isSaved = (id: string, text?: string, files?: StoredFile[]) => {
    const saved = lastSaved.get(id)
    const draft = {
      id,
      text: text ?? saved?.text ?? '',
      ...(files ? { attachmentIds: idsOf(files) } : {}),
    }
    return !sent.has(id) && store.isSaved(saved, draft)
  }

  /** What was written here and has not been saved. */
  const written = (id: string): UnsavedDraft | null => {
    const mine = mineOf(id)
    return mine?.saved ? null : mine
  }

  const unsavedDraft = (id: string): UnsavedDraft | null => {
    const carried = inHand.get(id)
    const mine = written(id)
    if (!carried || !mine) return carried ?? mine
    const both = joinDrafts(
      { text: carried.text ?? '', files: carried.files ?? [] },
      mine,
    )
    return {
      ...(carried.text === undefined && mine.text === undefined
        ? {}
        : { text: both.text }),
      ...(carried.files || mine.files ? { files: both.files } : {}),
      bases: [...(carried.bases ?? []), ...(mine.bases ?? [])],
    }
  }

  /** A save always carries the words: as they were last known, if untouched. */
  const save = (id: string, { text, files }: UnsavedDraft) =>
    saveDraft(store, id, {
      text:
        text ??
        lastSaved.get(id)?.text ??
        store.conversation(id)?.draftText ??
        '',
      attachmentIds: files && idsOf(files),
    })

  const show = (id: string, text: string, chips: Attachment[]) =>
    store.patch(id, (c) => ({
      ...c,
      draftText: text || undefined,
      draftAttachments: chips.length > 0 ? chips : undefined,
    }))

  const forget = (id: string) => {
    texts.delete(id)
    attachments.delete(id)
    lastSaved.delete(id)
    sent.delete(id)
    read.delete(id)
  }

  const inTime = async (work: Promise<void> | undefined, tooLate: string) => {
    if (!work) return
    let timer: ReturnType<typeof setTimeout> | undefined
    const late = new Promise<never>((_resolve, reject) => {
      timer = setTimeout(() => reject(new Error(tooLate)), SEND_WAIT_MS)
    })
    await Promise.race([work, late]).finally(() => clearTimeout(timer))
  }

  const settle = async (id: string) => {
    // The composer that just went leaves its last words in the draft first.
    await new Promise((resolve) => setTimeout(resolve, 0))
    if (!(await store.sendsSettled(id, SEND_WAIT_MS)))
      throw new Error(STILL_SENDING)
    await inTime(store.uploads.get(id), STILL_STORING)
  }

  /** Save the draft here, or pass it on if another window has the chat. */
  const letGo = (id: string, taken: () => boolean) =>
    inTurn(id, async (after): Promise<PassedOn | null> => {
      await settle(id)
      if (taken()) store.cancel(id)
      else store.flush()
      const saving = store.saves.get(id)
      await inTime(saving, STILL_SAVING)
      if (!taken()) {
        if (hasUnstoredDraftAttachments(attachments.get(id) ?? []))
          throw new Error('A file in your message could not be stored.')
        // A save that failed says so here: the one above only logs it.
        const left = written(id)
        if (left) await save(id, left)
        forget(id)
        show(id, '', [])
        return null
      }
      // Saved words count too: the other window may have read the draft before.
      const unsaved = mineOf(id) ?? undefined
      const changed = after || Boolean(saving) || Boolean(unsaved)
      // A file that could not be stored can't go along: it waits here.
      const left = (attachments.get(id) ?? []).filter((a) => !a.attachmentId)
      forget(id)
      if (left.length > 0) attachments.set(id, left)
      show(id, '', left)
      return { changed, unsaved }
    })

  const handOverDraft = async (id: string, taken = () => false) => {
    if (store.conversation(id)?.draft) throw new Error('Send a message first.')
    return store.shared ? letGo(id, taken) : null
  }

  const passOnDraft = async (id: string): Promise<PassedOn> => {
    const nothing = { changed: false }
    if (!store.shared || store.conversation(id)?.draft) return nothing
    return (await letGo(id, () => true)) ?? nothing
  }

  /** The chips of `files`; those this window has already keep their bytes. */
  const chipsOf = (files: StoredFile[], chips: readonly Attachment[]) => {
    const known = new Map(chips.map((chip) => [chip.attachmentId, chip]))
    return [
      ...files.map((file): Attachment => known.get(file.attachmentId) ?? file),
      ...chips.filter((chip) => !chip.attachmentId),
    ]
  }

  /** In the composer and not saved: the next key pressed, or window, does that. */
  const keep = (id: string, text: string, chips: Attachment[]) => {
    texts.set(id, text)
    attachments.delete(id)
    attachments.set(id, chips)
    show(id, text, chips)
  }

  const takeBack = async (id: string, unsaved?: UnsavedDraft) => {
    // Whatever still finds its way into the draft here (a message that fails,
    // a file) is part of what is joined, and none of its saves may come after:
    // not the one that waits for the next key, nor one behind a slow one.
    await settle(id).catch(() => {})
    store.cancel(id)
    await inTime(store.saves.get(id), STILL_SAVING).catch(() => {})
    // Written here, saved or not: whoever let go may have saved over it.
    const own = mineOf(id)
    const chips = attachments.get(id) ?? []
    let there: Draft = { text: '', files: [] }
    let failure: unknown
    let changed = false
    try {
      const meta = await getSession(id)
      if (!meta) return
      there = {
        text: typeof meta.draft === 'string' ? meta.draft : '',
        files: storedFiles(draftAttachmentsFromMeta(meta) ?? []),
      }
    } catch (error) {
      if (!unsaved && !own) throw error
      failure = error
    }
    const [theirs, mine] = failure
      ? [unsaved, own]
      : relevantDrafts(there, unsaved, own)
    let next = theirs ? joinDrafts(there, theirs, true) : there
    if (mine) next = joinDrafts(next, mine)
    if (failure) lastSaved.delete(id)
    else {
      const holds = { text: there.text, attachmentIds: idsOf(there.files) }
      lastSaved.set(id, { ...holds, read: true })
      const attachmentIds = idsOf(next.files)
      changed = !store.isSaved(holds, { id, text: next.text, attachmentIds })
    }
    if (changed)
      await save(id, next).catch((error) => {
        failure = error
      })
    const shown = chipsOf(next.files, chips)
    if (failure) keep(id, next.text, shown)
    else {
      texts.delete(id)
      attachments.delete(id)
      read.delete(id)
      if (shown.some((chip) => chip.file)) attachments.set(id, shown)
    }
    // Saved first: a chat this window's list lacks loses nothing.
    for (
      const until = Date.now() + LIST_WAIT_MS;
      !store.conversation(id) && Date.now() < until;
    )
      await new Promise((resolve) => setTimeout(resolve, LIST_CHECK_MS))
    show(id, next.text, shown)
  }

  const takeBackDraft = async (id: string, unsaved?: UnsavedDraft) => {
    if (!store.shared) {
      if (!unsaved) return
      // The sessions are away for the moment. The words wait in the composer.
      const seen = store.conversation(id)
      const chips = attachments.get(id) ?? seen?.draftAttachments ?? []
      const here = {
        text: texts.get(id) ?? seen?.draftText ?? '',
        files: storedFiles(chips),
      }
      const next = joinDrafts(here, unsaved, true)
      keep(id, next.text, chipsOf(next.files, chips))
      return
    }
    if (unsaved) inHand.set(id, unsaved)
    await inTurn(id, () => takeBack(id, unsaved)).finally(() => {
      if (inHand.get(id) === unsaved) inHand.delete(id)
    })
  }

  return {
    handOverDraft,
    passOnDraft,
    takeBackDraft,
    unsavedDraft,
  }
}
