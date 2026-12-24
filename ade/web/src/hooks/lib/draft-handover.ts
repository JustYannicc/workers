/**
 * What a chat has unsent, passed from one browser window to another. Only one
 * window at a time holds a chat's draft, and only that one writes it: the one
 * that lets go saves its words with the session, or sends them along when
 * another window has the chat already. Where two windows wrote something
 * different, both are kept.
 */

import {
  draftWithPulledBack,
  missingFromComposer,
} from '@/components/chat/stop-queued'
import {
  type DraftAttachmentStore,
  draftAttachmentsFromMeta,
  hasUnstoredDraftAttachments,
} from '@/lib/attachments/draft-attachments'
import { chatSendsSettled } from '@/lib/chat-sends'
import { getSession, setSessionDraft } from '@/lib/sessions/api'
import type { Attachment, Conversation } from '@/types/chat'
import type { PendingDraft, SavedDraft } from '../use-conversations'

/** A file the session already stores, as a message to another window carries it. */
type StoredFile = Pick<Attachment, 'id' | 'name' | 'size' | 'type'> & {
  attachmentId: string
}

/** Words and stored files of a draft that may not have reached the session. */
export interface UnsavedDraft {
  text: string
  /** Absent while the files are as they were. */
  files?: StoredFile[]
  /** What it was written over; absent when that can't be told. */
  base?: SavedDraft
}

/** What a window had that the one with the chat has to know about. */
export interface PassedOn {
  /** The session's draft changed, or there are words to add to it. */
  changed: boolean
  unsaved?: UnsavedDraft
}

export interface DraftHandover {
  /**
   * Wait for what is still on its way out of the composer: messages being
   * sent, files being stored. Throws when that takes too long.
   */
  settleDraft: (id: string) => Promise<void>
  /**
   * Save what is unsent in `id` and forget the copy here. Throws, and keeps
   * the copy, when it could not be saved.
   */
  handOverDraft: (id: string) => Promise<void>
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
  lastSaved: Map<string, SavedDraft>
  /** Uploads and saves still under way. */
  uploads: ReadonlyMap<string, Promise<void>>
  saves: ReadonlyMap<string, Promise<void>>
  /** Start the save that waits for the person to stop typing. */
  flush: () => void
  /** Drop that save instead. */
  cancel: (id: string) => void
  isSaved: (saved: SavedDraft | undefined, draft: PendingDraft) => boolean
}

/** A window that just opened has its list of chats on the way. */
const LIST_WAIT_MS = 5_000
const LIST_CHECK_MS = 50
/** The longest a message or a file may hold up a chat that moves. */
export const SEND_WAIT_MS = 30_000

const STILL_SENDING = 'A message is still being sent.'
const STILL_STORING = 'A file is still being stored.'

interface Draft {
  text: string
  files: StoredFile[]
}

const storedFiles = (chips: readonly Attachment[]): StoredFile[] =>
  chips.flatMap(({ id, name, size, type, attachmentId }) =>
    attachmentId ? [{ id, name, size, type, attachmentId }] : [],
  )
const idsOf = (files: readonly StoredFile[]) => files.map((f) => f.attachmentId)

/** Whether `part` already stands in `text`, as whole words. */
const holds = (text: string, part: string) =>
  missingFromComposer({ id: '', text: part, attachments: [] }, text, []) ===
  null

/**
 * `mine` put over `there`: simply the next version where it was written over
 * exactly that, both otherwise. The same words are never there twice. What
 * comes from another window goes ahead (`first`), as a message does that
 * returns to the composer.
 */
export function joinDrafts(
  there: Draft,
  mine: UnsavedDraft,
  first = false,
): Draft {
  const { base } = mine
  const [ahead, after] = first ? [mine, there] : [there, mine]
  const text =
    base?.text === there.text || holds(mine.text, there.text)
      ? mine.text
      : holds(there.text, mine.text)
        ? there.text
        : draftWithPulledBack(after.text, [{ id: 'ahead', text: ahead.text }])
  if (!mine.files) return { text, files: there.files }
  const kept = new Set(idsOf(mine.files))
  // Known before and not in `mine` any more: taken out, or sent.
  const gone = new Set(base?.attachmentIds?.filter((id) => !kept.has(id)))
  const others = there.files.filter(
    ({ attachmentId }) => !kept.has(attachmentId) && !gone.has(attachmentId),
  )
  return { text, files: [...others, ...mine.files] }
}

export function createDraftHandover(store: DraftHandoverStore): DraftHandover {
  const { texts, attachments, lastSaved } = store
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

  /** What was written here and has not been saved. */
  const written = (id: string): UnsavedDraft | null => {
    const text = texts.get(id)
    const chips = attachments.get(id)
    if (text === undefined && chips === undefined) return null
    const saved = lastSaved.get(id)
    const seen = store.conversation(id)?.draftText ?? ''
    const files = chips && storedFiles(chips)
    const draft = { text: text ?? seen, ...(files ? { files } : {}) }
    if (
      store.isSaved(saved, {
        id,
        text: draft.text,
        ...(files ? { attachmentIds: idsOf(files) } : {}),
      })
    )
      return null
    return { ...draft, base: saved ?? { text: seen } }
  }

  const unsavedDraft = (id: string): UnsavedDraft | null => {
    const carried = inHand.get(id)
    const mine = written(id)
    if (!carried || !mine) return carried ?? mine
    return {
      ...joinDrafts({ text: carried.text, files: carried.files ?? [] }, mine),
      base: carried.base,
    }
  }

  const save = async (id: string, { text, files }: UnsavedDraft) => {
    const attachmentIds = files && idsOf(files)
    await setSessionDraft(id, text || null, attachmentIds)
    lastSaved.set(id, {
      text,
      attachmentIds: attachmentIds ?? lastSaved.get(id)?.attachmentIds,
    })
  }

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
  }

  const settle = async (id: string) => {
    // The composer that just went leaves its last words in the draft first.
    await new Promise((resolve) => setTimeout(resolve, 0))
    if (!(await chatSendsSettled(id, SEND_WAIT_MS)))
      throw new Error(STILL_SENDING)
    const uploads = store.uploads.get(id)
    if (!uploads) return
    let timer: ReturnType<typeof setTimeout> | undefined
    const late = new Promise<never>((_resolve, reject) => {
      timer = setTimeout(() => reject(new Error(STILL_STORING)), SEND_WAIT_MS)
    })
    await Promise.race([uploads, late]).finally(() => clearTimeout(timer))
  }

  const settleDraft = async (id: string) => {
    if (store.shared) await settle(id)
  }

  const handOverDraft = async (id: string) => {
    if (store.conversation(id)?.draft) throw new Error('Send a message first.')
    if (!store.shared) return
    await inTurn(id, async () => {
      await settle(id)
      store.flush()
      await store.saves.get(id)
      if (hasUnstoredDraftAttachments(attachments.get(id) ?? []))
        throw new Error('A file in your message could not be stored.')
      // A save that failed says so here: the one above only logs it.
      const left = written(id)
      if (left) await save(id, left)
      forget(id)
      show(id, '', [])
    })
  }

  const passOnDraft = async (id: string): Promise<PassedOn> => {
    if (!store.shared || store.conversation(id)?.draft)
      return { changed: false }
    return inTurn(id, async (after) => {
      await settle(id)
      store.cancel(id)
      const saving = store.saves.get(id)
      await saving
      const unsaved = written(id) ?? undefined
      // A file that could not be stored can't go along: it waits here.
      const left = (attachments.get(id) ?? []).filter((a) => !a.attachmentId)
      forget(id)
      if (left.length > 0) attachments.set(id, left)
      show(id, '', left)
      return { changed: after || Boolean(saving) || Boolean(unsaved), unsaved }
    })
  }

  const takeBack = async (id: string, unsaved?: UnsavedDraft) => {
    // Written here, saved or not: whoever let go may have saved over it.
    const text = texts.get(id)
    const own = written(id) ?? (text === undefined ? null : { text })
    const chips = attachments.get(id) ?? []
    let there: Draft = { text: '', files: [] }
    let failure: unknown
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
    let next = unsaved ? joinDrafts(there, unsaved, true) : there
    if (own) next = joinDrafts(next, own)
    const attachmentIds = idsOf(next.files)
    lastSaved.set(id, { text: there.text, attachmentIds: idsOf(there.files) })
    const changed = !store.isSaved(lastSaved.get(id), {
      id,
      text: next.text,
      attachmentIds,
    })
    if (changed && !failure)
      await save(id, next).catch((error) => {
        failure = error
      })
    // The chips this window has already keep their bytes.
    const known = new Map(chips.map((chip) => [chip.attachmentId, chip]))
    const shown: Attachment[] = [
      ...next.files.map((file) => known.get(file.attachmentId) ?? file),
      ...chips.filter((chip) => !chip.attachmentId),
    ]
    if (failure) {
      // The words are here at least; the next key pressed saves them.
      texts.set(id, next.text)
      attachments.delete(id)
      attachments.set(id, shown)
    } else {
      texts.delete(id)
      attachments.delete(id)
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
    if (!store.shared) return
    if (unsaved) inHand.set(id, unsaved)
    await inTurn(id, () => takeBack(id, unsaved)).finally(() => {
      if (inHand.get(id) === unsaved) inHand.delete(id)
    })
  }

  return {
    settleDraft,
    handOverDraft,
    passOnDraft,
    takeBackDraft,
    unsavedDraft,
  }
}
