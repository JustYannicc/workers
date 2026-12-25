import type { EditorState } from '@tiptap/pm/state'
import { hashTriggerFn } from '../../lexical/FileMentionsPlugin'
import { atTriggerFn } from '../../lexical/MentionsPlugin'
import {
  agentSlashTriggerFn,
  slashTriggerFn,
} from '../../lexical/SlashCommandsPlugin'
import { isInCode } from './code-position'

/** The half-typed `/…`, `@…` or `#…` before the caret, and where it sits. */
export interface ComposerTrigger {
  kind: 'slash' | 'mention' | 'file'
  query: string
  from: number
  to: number
  /** Nothing but blanks stands before it: a `/` can be a command. */
  leads: boolean
}

export function findTrigger(
  state: EditorState,
  { ownCommands, files }: { ownCommands: boolean; files: boolean },
): ComposerTrigger | null {
  const { selection } = state
  const { $from } = selection
  // Code is literal.
  if (!selection.empty || isInCode(state)) return null
  const line = $from.parent.textBetween(
    0,
    $from.parentOffset,
    undefined,
    '\uFFFC',
  )
  const leads =
    $from.depth === 1 &&
    $from.parent.type.name === 'paragraph' &&
    /^\s*\S*$/.test(line) &&
    state.doc.textBetween(0, $from.before(), '\n', '\uFFFC').trim() === ''
  const found = (
    kind: ComposerTrigger['kind'],
    match: ReturnType<typeof atTriggerFn>,
  ) =>
    match && {
      kind,
      query: match.matchingString,
      from: $from.pos - match.replaceableString.length,
      to: $from.pos,
      leads,
    }
  return (
    found(
      'slash',
      (ownCommands ? agentSlashTriggerFn : slashTriggerFn)(line),
    ) ??
    found('mention', atTriggerFn(line)) ??
    (files ? found('file', hashTriggerFn(line)) : null)
  )
}
