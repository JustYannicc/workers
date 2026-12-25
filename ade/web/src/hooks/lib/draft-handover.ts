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
  mergeWritten,
  relevantDrafts,
  type StoredFile,
  sameIds,
  storedFiles,
  type UnsavedDraft,
  wholeOf,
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
  /** What is being joined right now, in no composer until that is done. */
  const inHand = new Map<string, { draft: UnsavedDraft | null }[]>()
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
    const files = chips && storedFiles(chips)
    const asRead =
      saved?.read &&
      sameIds(saved.attachmentIds ?? [], idsOf(files ?? [])) &&
      !hasUnstoredDraftAttachments(chips ?? [])
    if (text === undefined && (!chips || asRead)) return null
    const seen = store.conversation(id)
    const first = read.get(id) ?? { text: seen?.draftText ?? '' }
    const bases = [first, ...(sent.get(id) ?? [])]
    if (saved) bases.push(saved)
    // The same all the way: nobody changed them here.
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
      seen: {
        text: text ?? seen?.draftText ?? '',
        files: files ?? storedFiles(seen?.draftAttachments ?? []),
      },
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

  const unsavedDraft = (id: string): UnsavedDraft | null =>
    (inHand.get(id) ?? [])
      .map(({ draft }) => draft)
      .reduceRight((rest, draft) => mergeWritten(draft, rest), written(id))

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

  /** Everything written here, taken out of the composer's store. */
  const takeOut = (id: string) => {
    const seen = store.conversation(id)
    const written = {
      draft: mineOf(id),
      text: texts.get(id),
      chips: attachments.get(id),
      shown: { text: seen?.draftText, chips: seen?.draftAttachments },
    }
    texts.delete(id)
    attachments.delete(id)
    show(id, '', [])
    return written
  }

  /** As it was before `takeOut`, with what came in since ahead of it. */
  const putBack = (id: string, was: ReturnType<typeof takeOut>) => {
    const since = takeOut(id)
    const late = [since.text, was.text].filter((text) => text?.trim())
    if (since.text !== undefined || was.text !== undefined)
      texts.set(id, late.join('\n\n'))
    if (since.chips || was.chips)
      attachments.set(id, [...(since.chips ?? []), ...(was.chips ?? [])])
    show(
      id,
      texts.get(id) ?? was.shown.text ?? '',
      attachments.get(id) ?? was.shown.chips ?? [],
    )
  }

  /**
   * In the composer and not saved: the next key pressed, or window, does
   * that. What the session may hold meanwhile is what `drafts` came from.
   */
  const keep = (
    id: string,
    next: Draft,
    chips: Attachment[],
    drafts: readonly (UnsavedDraft | null | undefined)[],
  ) => {
    const before = lastSaved.get(id)
    const bases = drafts.flatMap((draft) => draft?.bases ?? [])
    const known = [
      ...(sent.get(id) ?? []),
      ...bases,
      ...(before ? [before] : []),
    ]
    lastSaved.delete(id)
    read.delete(id)
    sent.set(id, known.slice(-MAX_SENT))
    texts.set(id, next.text)
    attachments.delete(id)
    attachments.set(id, chips)
    show(id, next.text, chips)
  }

  /** One lost answer is no reason to show an empty draft: asked twice. */
  const readSession = async (id: string): Promise<Draft | null> => {
    const meta = await getSession(id).catch(() => getSession(id))
    return (
      meta && {
        text: typeof meta.draft === 'string' ? meta.draft : '',
        files: storedFiles(draftAttachmentsFromMeta(meta) ?? []),
      }
    )
  }

  const listed = async (id: string) => {
    for (
      const until = Date.now() + LIST_WAIT_MS;
      !store.conversation(id) && Date.now() < until;
    )
      await new Promise((resolve) => setTimeout(resolve, LIST_CHECK_MS))
  }

  const takeBack = async (
    id: string,
    unsaved: UnsavedDraft | undefined,
    carried: { draft: UnsavedDraft | null },
  ) => {
    // Whatever still finds its way into the draft here (a message that fails,
    // a file) is part of what is joined, and none of its saves may come after:
    // not the one that waits for the next key, nor one behind a slow one.
    await settle(id).catch(() => {})
    store.cancel(id)
    await inTime(store.saves.get(id), STILL_SAVING).catch(() => {})
    // Written here, saved or not: whoever let go may have saved over it. Out
    // of the store meanwhile, so what comes in from now on stands alone.
    const was = takeOut(id)
    const own = was.draft
    carried.draft = mergeWritten(unsaved ?? null, own)
    let session: Draft | null
    let failure = false
    try {
      session = await readSession(id)
    } catch (error) {
      if (!unsaved) {
        putBack(id, was)
        throw error
      }
      session = wholeOf(unsaved)
      failure = true
    }
    if (!session) {
      putBack(id, was)
      return
    }
    const [theirs, mine] = relevantDrafts(session, unsaved, own)
    let next = theirs ? joinDrafts(session, theirs, true) : session
    if (mine) next = joinDrafts(next, mine)
    let chips = was.chips ?? []
    const holds = { text: session.text, attachmentIds: idsOf(session.files) }
    if (!failure) lastSaved.set(id, { ...holds, read: true })
    let changed = !store.isSaved(holds, {
      id,
      text: next.text,
      attachmentIds: idsOf(next.files),
    })
    // Round again only for words that came in meanwhile: a message can hang
    // longer than anybody waits for it, and fail then. The composer is off the
    // page, so there are as many rounds as such messages.
    const bases = [holds, ...(unsaved?.bases ?? []), ...(own?.bases ?? [])]
    for (;;) {
      carried.draft = { ...next, bases, seen: next }
      await inTime(store.saves.get(id), STILL_SAVING).catch(() => {})
      if (changed && !failure)
        await save(id, next).catch(() => {
          failure = true
        })
      // Saved first: a chat this window's list lacks loses nothing.
      await listed(id)
      if (!texts.has(id) && !attachments.has(id)) break
      store.cancel(id)
      const late = takeOut(id)
      read.delete(id)
      const { text } = late
      const files = storedFiles(late.chips ?? [])
      next = joinDrafts(next, { text, files }, true)
      chips = [...chips, ...(late.chips ?? [])]
      changed = true
    }
    const shown = chipsOf(next.files, chips)
    if (failure) {
      keep(id, next, shown, [unsaved, own])
      return
    }
    // The composer shows what the session holds: nobody has touched it since.
    const now = { text: next.text, attachmentIds: idsOf(next.files) }
    lastSaved.set(id, { ...now, read: true })
    read.delete(id)
    if (shown.some((chip) => chip.file)) attachments.set(id, shown)
    show(id, next.text, shown)
  }

  const takeBackDraft = async (id: string, unsaved?: UnsavedDraft) => {
    if (!store.shared) {
      if (!unsaved) return
      // The sessions are away for the moment. The words wait in the composer.
      const { draft: own, chips = [] } = takeOut(id)
      let next = joinDrafts(wholeOf(unsaved), unsaved, true)
      if (own) next = joinDrafts(next, own)
      keep(id, next, chipsOf(next.files, chips), [unsaved, own])
      return
    }
    const carried = { draft: unsaved ?? null }
    inHand.set(id, [...(inHand.get(id) ?? []), carried])
    await inTurn(id, () => takeBack(id, unsaved, carried)).finally(() => {
      const rest = (inHand.get(id) ?? []).filter((one) => one !== carried)
      if (rest.length > 0) inHand.set(id, rest)
      else inHand.delete(id)
    })
  }

  return {
    handOverDraft,
    passOnDraft,
    takeBackDraft,
    unsavedDraft,
  }
}
