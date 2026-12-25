// Copyright (c) 2026 T3 Tools Inc. MIT License, see ade/NOTICE.
// Changed for ADE.

import { type RefObject, useCallback, useEffect, useRef, useState } from 'react'
import { errText } from '@/lib/errors'
import { matchesKeybinding } from '@/lib/keybindings/registry'
import {
  putBackStashed,
  type StashedPrompt,
  type StashRow,
  settleStashed,
  takeStashed,
  usePromptStash,
} from '@/lib/prompt-stash'
import { composerFor, onLastKeyDown } from '@/lib/type-to-compose'
import type { Attachment } from '@/types/chat'

/** What the stash needs of the draft (`use-draft-state`). */
interface StashedDraft {
  hasContent: boolean
  files: readonly Attachment[]
  blocked: boolean
  /** Put the draft aside; it is in the stash or still here. */
  stash: () => Promise<void>
  /** Add a prompt below the draft; false when there is no editor any more. */
  unstash: (entry: StashedPrompt) => Promise<boolean>
  say: (notice: string) => void
}

export interface ComposerStash {
  rows: readonly StashRow[]
  /** Why this browser keeps none. */
  refused?: string
  open: boolean
  /** Those deleted here, until the list closes. */
  deleted: readonly StashedPrompt[]
  /** The shortcut: put the draft aside, or get one back. */
  press: () => void
  toggle: () => void
  close: () => void
  restore: (id: string) => void
  remove: (id: string) => void
  undoRemove: () => void
}

/**
 * Prompts with files that are back in a chat's box, by chat. The words of a
 * draft are saved at once; its files only once the chat's session has them,
 * and in a new chat with the first message. Until then the stash keeps them.
 */
const unsettled = new Map<string, Set<string>>()

const GONE = 'It was already restored or deleted in another tab.'

export function useComposerStash(
  shellRef: RefObject<HTMLElement | null>,
  chat: { composerId: string; sessionId?: string },
  draft: StashedDraft,
): ComposerStash {
  const list = usePromptStash()
  const { rows } = list
  const { composerId, sessionId = composerId } = chat
  const [open, setOpen] = useState(false)
  const [deleted, setDeleted] = useState<readonly StashedPrompt[]>([])
  const draftRef = useRef(draft)
  draftRef.current = draft
  // One at a time: a second press must not take a second prompt.
  const busy = useRef(false)
  const once = useCallback(async (work: () => Promise<void>) => {
    if (busy.current) return
    busy.current = true
    try {
      await work()
    } catch (err) {
      draftRef.current.say(`The stash could not be used: ${errText(err)}`)
    } finally {
      busy.current = false
    }
  }, [])

  // Closed, or the chat left: what was deleted is deleted for good.
  const deletedRef = useRef(deleted)
  deletedRef.current = deleted
  const settleDeleted = useCallback(() => {
    for (const { id } of deletedRef.current)
      void settleStashed(id).catch(() => undefined)
  }, [])
  useEffect(() => settleDeleted, [settleDeleted])
  const close = useCallback(() => {
    settleDeleted()
    setOpen(false)
    setDeleted([])
  }, [settleDeleted])

  const { hasContent, files } = draft
  const stored = files.every(({ attachmentId }) => attachmentId)
  const settle = useCallback(() => {
    for (const id of unsettled.get(sessionId) ?? [])
      void settleStashed(id).catch(() => undefined)
    unsettled.delete(sessionId)
  }, [sessionId])
  useEffect(() => {
    // Sent or emptied, or the session has every file.
    if (!hasContent || stored) settle()
  }, [hasContent, stored, settle])
  const restore = useCallback(
    (id: string) =>
      void once(async () => {
        const entry = await takeStashed(id)
        close()
        if (!entry) return draftRef.current.say(GONE)
        const back = await draftRef.current.unstash(entry).catch(() => false)
        // The chat was closed meanwhile.
        if (!back) return putBackStashed(entry)
        if (entry.files.length === 0) return settleStashed(entry.id)
        const waiting = unsettled.get(sessionId) ?? new Set()
        unsettled.set(sessionId, waiting.add(entry.id))
      }),
    [once, close, sessionId],
  )
  const remove = useCallback(
    (id: string) =>
      void once(async () => {
        const entry = await takeStashed(id)
        if (entry) setDeleted((before) => [...before, entry])
      }),
    [once],
  )
  const undoRemove = () =>
    void once(async () => {
      const last = deleted.at(-1)
      if (!last) return
      await putBackStashed(last)
      setDeleted(deleted.slice(0, -1))
    })

  const press = () => {
    if (open) return close()
    if (draft.blocked) return
    if (draft.hasContent) return void once(draft.stash)
    if (rows.length === 1 && rows[0].readable) return restore(rows[0].id)
    setOpen(true)
  }
  const openRef = useRef(open)
  openRef.current = open
  const pressRef = useRef(press)
  pressRef.current = press
  useEffect(
    () =>
      onLastKeyDown((event) => {
        if (event.defaultPrevented) return
        if (!matchesKeybinding('composer.stash', event)) return
        // Pages have a Save of their own: only from this composer or its list,
        // or from nowhere in its pane.
        const { target } = event
        const mine =
          target instanceof Element &&
          (shellRef.current?.contains(target) ||
            (openRef.current && target.closest('[data-stash-list]') !== null))
        if (!mine && composerFor(event)?.id !== composerId) return
        event.preventDefault()
        if (!event.repeat) pressRef.current()
      }),
    [shellRef, composerId],
  )

  return {
    rows,
    ...(list.state === 'refused' ? { refused: list.reason } : {}),
    open,
    deleted,
    press,
    toggle: () => (open ? close() : setOpen(true)),
    close,
    restore,
    remove,
    undoRemove,
  }
}
