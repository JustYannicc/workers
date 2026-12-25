// Copyright (c) 2026 T3 Tools Inc. MIT License, see ade/NOTICE.
// Changed for ADE.

import { type RefObject, useCallback, useEffect, useRef, useState } from 'react'
import { composerTarget } from '@/lib/composer-insert'
import { errText } from '@/lib/errors'
import { matchesKeybinding } from '@/lib/keybindings/registry'
import {
  putBackStashed,
  type StashedPrompt,
  type StashRow,
  takeStashed,
  usePromptStash,
} from '@/lib/prompt-stash'
import { goesNowhere, onLastKeyDown } from '@/lib/type-to-compose'

/** What the stash needs of the draft (`use-draft-state`). */
interface StashedDraft {
  hasContent: boolean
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
  /** The last one deleted here, until the list closes. */
  deleted: StashedPrompt | null
  /** The shortcut: put the draft aside, or get one back. */
  press: () => void
  toggle: () => void
  close: () => void
  restore: (id: string) => void
  remove: (id: string) => void
  undoRemove: () => void
}

const GONE = 'It was already restored or deleted in another tab.'

export function useComposerStash(
  shellRef: RefObject<HTMLElement | null>,
  composerId: string,
  draft: StashedDraft,
): ComposerStash {
  const list = usePromptStash()
  const { rows } = list
  const [open, setOpen] = useState(false)
  const [deleted, setDeleted] = useState<StashedPrompt | null>(null)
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

  const close = useCallback(() => {
    setOpen(false)
    setDeleted(null)
  }, [])
  const restore = useCallback(
    (id: string) =>
      void once(async () => {
        const entry = await takeStashed(id)
        close()
        if (!entry) return draftRef.current.say(GONE)
        const back = await draftRef.current.unstash(entry).catch(() => false)
        // The chat was closed meanwhile.
        if (!back) await putBackStashed(entry)
      }),
    [once, close],
  )
  const remove = useCallback(
    (id: string) =>
      void once(async () => {
        setDeleted(await takeStashed(id))
      }),
    [once],
  )
  const undoRemove = () =>
    void once(async () => {
      if (deleted) await putBackStashed(deleted)
      setDeleted(null)
    })

  const press = () => {
    if (open) return close()
    if (draft.blocked) return
    if (draft.hasContent) return void once(draft.stash)
    if (rows.length === 1 && rows[0].readable) return restore(rows[0].id)
    setOpen(true)
  }
  const pressRef = useRef(press)
  pressRef.current = press
  useEffect(
    () =>
      onLastKeyDown((event) => {
        if (event.defaultPrevented) return
        if (!matchesKeybinding('composer.stash', event)) return
        // Pages have a Save of their own: only from this composer, or from
        // nowhere, where it is the one used last.
        const mine =
          event.target instanceof Node &&
          shellRef.current?.contains(event.target)
        if (!mine && !(goesNowhere(event) && composerTarget() === composerId))
          return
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
