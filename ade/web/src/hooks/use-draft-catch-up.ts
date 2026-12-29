import { type RefObject, useCallback, useEffect, useMemo, useRef } from 'react'
import {
  type DraftAttachmentStore,
  draftAttachmentIds,
  draftAttachmentOffsets,
  draftFromMeta,
  reconcileDraftAttachments,
} from '@/lib/attachments/draft-attachments'
import { joinDrafts } from '@/lib/join-drafts'
import { replaceLiveDraft } from '@/lib/live-drafts'
import { getSession } from '@/lib/sessions/api'
import type { DraftContent } from '@/lib/unsent-elsewhere'
import type { Attachment, Conversation } from '@/types/chat'
import type { SavedDraft } from './use-conversations'

/** After such a pause the next key may be the first since another browser. */
const PAUSE_MS = 5_000

interface Known extends DraftContent {
  /** Where the stored files stand in the text, by server id. */
  places: Record<string, number>
}

const known = (text: string, files: Attachment[]): Known => ({
  text,
  files: draftAttachmentIds(files),
  places: draftAttachmentOffsets(files),
})

const isEmpty = ({ text, files }: DraftContent) =>
  !text.trim() && files.length === 0

/** `places`: the session keeps them. One that doesn't says nothing of a file's
 *  place, which is no change. */
const isSame = (a: Known, b: Known, places: boolean) =>
  (a.text === b.text || (!a.text.trim() && !b.text.trim())) &&
  a.files.join() === b.files.join() &&
  (!places || a.files.every((id) => a.places[id] === b.places[id]))

/**
 * Saving a draft makes no event, so what another browser wrote in a chat is
 * looked up when the chat is opened here, when the person comes back to this
 * window, and at the first key after a pause: a window that kept the focus
 * while they wrote on their phone hears of nothing else. The composer shows it, before the first key would save an
 * older text over it. What is written here until the answer comes is kept
 * with it (`joinTexts`).
 *
 * One that is empty there takes nothing away here: it may have been emptied
 * by a browser that never knew this draft.
 */
export function useDraftCatchUp({
  enabled,
  watched,
  conversationsRef,
  draftTextsRef,
  draftAttachmentsRef,
  lastSavedDraftRef,
  isSaving,
  setConversations,
  save,
}: {
  enabled: boolean
  /** The chats that are open in this window (server-backed ones). */
  watched: readonly string[]
  conversationsRef: RefObject<Conversation[]>
  draftTextsRef: RefObject<Map<string, string>>
  draftAttachmentsRef: RefObject<DraftAttachmentStore>
  lastSavedDraftRef: RefObject<Map<string, SavedDraft>>
  /** Something in the composer hasn't reached the session yet. */
  isSaving: (id: string) => boolean
  setConversations: (change: (list: Conversation[]) => Conversation[]) => void
  save: (id: string, draft: { text: string; attachmentIds: string[] }) => void
}) {
  /** What this tab saved while a read was under way, by chat. A read whose
   *  entry is gone belongs to a connection that is. */
  const written = useRef(new Map<string, Set<string>>())
  const noteSaved = useCallback((id: string, text: string) => {
    written.current.get(id)?.add(text)
  }, [])
  /** The draft of the session that each open composer was filled with. A list
   *  that is read again changes the conversation, not the composer. */
  const filled = useRef(new Map<string, Known>())
  /** When a key was last pressed in each chat, or its draft was read. */
  const lastKey = useRef(new Map<string, number>())

  const latest = useRef({ isSaving, save })
  useEffect(() => {
    latest.current = { isSaving, save }
  })

  const catchUp = useCallback(
    async (id: string) => {
      const chatNow = () => conversationsRef.current.find((c) => c.id === id)
      const filesOf = (chat: Conversation) =>
        draftAttachmentsRef.current.get(id) ?? chat.draftAttachments ?? []
      const chat = chatNow()
      // Words on their way there are newer than anything it holds.
      if (!chat || chat.draft || written.current.has(id)) return
      if (latest.current.isSaving(id)) return
      const first = filled.current.get(id)
      const saved = lastSavedDraftRef.current.get(id)
      const before: Known = {
        text: saved?.text ?? first?.text ?? '',
        files: saved?.attachmentIds ?? first?.files ?? [],
        places: saved?.offsets ?? first?.places ?? {},
      }
      const ours = new Set<string>()
      written.current.set(id, ours)
      lastKey.current.set(id, Date.now())
      let current = true
      const meta = await getSession(id).finally(() => {
        current = written.current.get(id) === ours
        if (current) written.current.delete(id)
      })
      const open = chatNow()
      if (!current || !meta || !open || open.draft) return
      const theirs = draftFromMeta(meta)
      const places = meta.draft_attachment_offsets !== undefined
      const goesOn = (theirs.draftText ?? '').startsWith(before.text)
      const parked = (theirs.draftAttachments ?? []).map((a) => {
        const offset = before.places[a.attachmentId ?? '']
        if (places || !goesOn || a.offset !== undefined) return a
        return offset === undefined ? a : { ...a, offset }
      })
      const there = known(theirs.draftText ?? '', parked)
      if (
        isEmpty(there) ||
        ours.has(there.text) ||
        isSame(there, before, places)
      )
        return

      const wrote = ours.size > 0 || latest.current.isSaving(id)
      const here = filesOf(open)
      const { text, files } = joinDrafts(
        before,
        { text: draftTextsRef.current.get(id) ?? before.text, files: here },
        {
          text: there.text,
          files: reconcileDraftAttachments(here, parked) ?? [],
        },
      )
      draftTextsRef.current.set(id, text)
      draftAttachmentsRef.current.delete(id)
      draftAttachmentsRef.current.set(id, files)
      filled.current.set(id, there)
      const ids = draftAttachmentIds(files)
      const more = wrote || !isSame(known(text, files), there, places)
      // A save from here may have gone over theirs: only the next one tells.
      if (more) lastSavedDraftRef.current.delete(id)
      else
        lastSavedDraftRef.current.set(id, {
          text: there.text,
          attachmentIds: [...there.files],
          offsets: there.places,
        })
      setConversations((list) =>
        list.map((c) =>
          c.id === id
            ? {
                ...c,
                draftText: there.text || undefined,
                draftAttachments: files.length > 0 ? files : undefined,
              }
            : c,
        ),
      )
      replaceLiveDraft(id, text)
      if (more) latest.current.save(id, { text, attachmentIds: ids })
    },
    [
      conversationsRef,
      draftAttachmentsRef,
      draftTextsRef,
      lastSavedDraftRef,
      setConversations,
    ],
  )

  const looked = useRef<ReadonlySet<string>>(new Set())
  const signature = JSON.stringify(watched)
  useEffect(() => {
    const open = JSON.parse(signature) as string[]
    for (const id of filled.current.keys())
      if (!open.includes(id)) {
        filled.current.delete(id)
        lastKey.current.delete(id)
      }
    for (const id of open) {
      const chat = conversationsRef.current.find((c) => c.id === id)
      if (!chat || filled.current.has(id)) continue
      const files = draftAttachmentsRef.current.get(id) ?? chat.draftAttachments
      const text = draftTextsRef.current.get(id) ?? chat.draftText ?? ''
      filled.current.set(id, known(text, files ?? []))
    }
    if (!enabled) {
      // Who knows what was written while there was no connection.
      looked.current = new Set()
      written.current.clear()
      return
    }
    const look = (ids: readonly string[]) => {
      // Not to be had now: the chat keeps what it has, as before.
      for (const id of ids) void catchUp(id).catch(() => undefined)
    }
    look(open.filter((id) => !looked.current.has(id)))
    looked.current = new Set(open)
    const back = () => {
      if (document.visibilityState === 'visible') look(open)
    }
    window.addEventListener('focus', back)
    document.addEventListener('visibilitychange', back)
    return () => {
      window.removeEventListener('focus', back)
      document.removeEventListener('visibilitychange', back)
    }
  }, [
    enabled,
    signature,
    catchUp,
    conversationsRef,
    draftAttachmentsRef,
    draftTextsRef,
  ])

  /** The text of a composer is about to change. */
  const beforeKey = useCallback(
    (id: string) => {
      const now = Date.now()
      const last = lastKey.current.get(id) ?? 0
      lastKey.current.set(id, now)
      if (now - last < PAUSE_MS || !looked.current.has(id)) return
      void catchUp(id).catch(() => undefined)
    },
    [catchUp],
  )
  return useMemo(() => ({ beforeKey, noteSaved }), [beforeKey, noteSaved])
}
