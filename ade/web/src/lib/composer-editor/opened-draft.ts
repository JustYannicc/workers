import type { Node as ProseMirrorNode, Schema } from '@tiptap/pm/model'
import { buildDocJson } from './from-markdown'
import { serializeEditorDoc } from './to-markdown'

/** A saved draft as the editor opened it. */
export interface OpenedDraft {
  readonly text: string
  readonly doc: ProseMirrorNode
}

export function openDraft(schema: Schema, text: string): OpenedDraft {
  return { text, doc: schema.nodeFromJSON(buildDocJson(text)) }
}

/**
 * The text to save for `doc`. Until the person changes something (or after
 * they undo it) that is the text they had, byte for byte: writing the document
 * out again can add a blank line where Markdown would otherwise read two
 * blocks as one, and respell doubled emphasis (`**~~a~~**`), and opening a
 * draft must not change it.
 *
 * Offsets into the document (`RichDocMap`) belong to `serializeEditorDoc`'s
 * own `value`, not to this text.
 */
export function draftText(doc: ProseMirrorNode, opened: OpenedDraft): string {
  const { value } = serializeEditorDoc(doc)
  return value === serializeEditorDoc(opened.doc).value ? opened.text : value
}
