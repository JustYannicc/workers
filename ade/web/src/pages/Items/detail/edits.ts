import { useState } from 'react'
import type { ItemAction } from '../types'
import { textField } from './files/actions'
import {
  changeDrafts,
  type Edit,
  readDrafts,
  useDrafts,
} from './files/review-drafts'

export const TITLE = ':title'
export const DESCRIPTION = ':description'

function keep(key: string, name: string, edit: Edit | null): void {
  changeDrafts(key, ({ edits, ...drafts }) => {
    const { [name]: _, ...others } = edits ?? {}
    const next = edit ? { ...others, [name]: edit } : others
    return Object.keys(next).length > 0 ? { ...drafts, edits: next } : drafts
  })
}

/** Only what was sent goes: something written meanwhile stays. */
export function dropEdit(key: string, name: string, sent: string): void {
  if (readDrafts(key).edits?.[name]?.text.trim() === sent.trim())
    keep(key, name, null)
}

/** Whose text an `edit` sent, and that text. */
export function editSent(
  action: ItemAction,
  extra: Record<string, unknown>,
  about?: string,
): [name: string, text: string] {
  if (about) return [about, String(extra[textField(action)] ?? '')]
  return extra.title === undefined
    ? [DESCRIPTION, String(extra.body ?? '')]
    : [TITLE, String(extra.title)]
}

/**
 * A text that is being changed. Once it says something else it is kept with
 * the other drafts: its place can be folded, moved or drawn anew.
 */
export function useEdit(key: string, name: string) {
  const [opened, setOpened] = useState<string | null>(null)
  const kept = useDrafts(key).edits?.[name]
  const edit = kept ?? (opened === null ? null : { from: opened, text: opened })
  return {
    /** `null` while nobody changes it. */
    edit,
    begin: setOpened,
    write: (text: string) => {
      if (!edit) return
      const isSame = text === edit.from
      setOpened(isSame ? edit.from : null)
      keep(key, name, isSame ? null : { from: edit.from, text })
    },
    cancel: () => {
      keep(key, name, null)
      setOpened(null)
    },
    /** `text` is there now. */
    saved: (text: string) => {
      dropEdit(key, name, text)
      setOpened(null)
    },
  }
}
