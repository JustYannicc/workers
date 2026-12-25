import type { CodeViewDiffItem } from '@pierre/diffs'
import { createContext, use } from 'react'
import type { ChangedFile, ItemAction, ItemAnswer } from '../../types'
import type { Notes } from './threads'

/** A file in the viewer, with what its head shows. */
export interface CodeItem extends CodeViewDiffItem<Notes> {
  file: ChangedFile
  viewed: boolean
  /** It was ticked and has changed since. */
  changed: boolean
  loading: boolean
}

/** What the parts drawn inside the viewer need. It draws them on its own. */
export interface Code {
  answer: ItemAnswer
  /** Where the drafts of this item are kept. */
  drafts: string
  head: string
  canComment: boolean
  /** Folds or unfolds one file. */
  fold: (path: string, folded: boolean) => void
  tick: (file: ChangedFile, viewed: boolean) => void
  /** Reads the patch of a file that was too big to come with the others. */
  load: (path: string) => void
  /** Starts to choose lines with the keyboard. */
  choose: (path: string) => void
  /** Does it, after a question where the action wants one; `false`: it was
   * called off. Then the item is read again, whatever became of it. */
  act: (
    action: ItemAction,
    extra: Record<string, unknown>,
    title: string,
  ) => Promise<boolean>
  next: {
    more: boolean
    loading: boolean
    failed: string | null
    load: () => void
    /** How many files are there: after each part it looks again. */
    loaded: number
  }
}

export const CodeContext = createContext<Code | null>(null)

export function useCode(): Code {
  const code = use(CodeContext)
  if (!code) throw new Error('Outside of the code tab')
  return code
}
