import type { Editor } from '@tiptap/core'
import { closeHistory } from '@tiptap/pm/history'
import type { Node as ProseMirrorNode, Schema } from '@tiptap/pm/model'
import { EditorState, Selection, TextSelection } from '@tiptap/pm/state'
import type { ComposerListEdit } from '@/lib/composer-editor/list-continuation'
import {
  flatToMarkdown,
  flatToPm,
  markdownToFlat,
  pmToFlat,
  serializedMarkdownOffset,
} from '@/lib/composer-editor/offsets'
import { type OpenedDraft, openDraft } from '@/lib/composer-editor/opened-draft'
import { serializeEditorDoc } from '@/lib/composer-editor/to-markdown'
import { COMPOSER_ATTACHMENT_NODE } from './nodes'

export type ChipPlacement = 'caret' | 'start' | 'end'

/** A message's words, and where each file's chip sits in them. */
export interface SentDraft {
  text: string
  chips: Array<{ id: string; offset: number }>
}

/** The chips in `doc`, in reading order. */
export function attachmentIds(doc: ProseMirrorNode): string[] {
  const ids: string[] = []
  doc.descendants((node) => {
    if (node.type.name === COMPOSER_ATTACHMENT_NODE) ids.push(node.attrs.id)
  })
  return ids
}

/**
 * The draft as a message: the document's own Markdown, which the chips' places
 * are measured in. What is saved meanwhile is `draftText`.
 */
export function sentDraft(doc: ProseMirrorNode): SentDraft {
  const map = serializeEditorDoc(doc)
  return {
    text: map.value,
    chips: map.runs.flatMap((run) =>
      run.nodeName === COMPOSER_ATTACHMENT_NODE
        ? [
            {
              id: String(doc.nodeAt(run.pmPos)?.attrs.id ?? ''),
              offset: run.mdStart + run.openLen,
            },
          ]
        : [],
    ),
  }
}

/** Chips to insert, each followed by a space so typing carries on after it. */
function chipContent(
  schema: Schema,
  ids: readonly string[],
  spaced = true,
): ProseMirrorNode[] {
  const type = schema.nodes[COMPOSER_ATTACHMENT_NODE]
  return ids.flatMap((id) =>
    spaced ? [type.create({ id }), schema.text(' ')] : [type.create({ id })],
  )
}

/** Put chips into the draft: at the caret, or in its first or last line. */
export function insertChips(
  editor: Editor,
  ids: readonly string[],
  placement: ChipPlacement,
  spaced = true,
): void {
  if (ids.length === 0) return
  const { state } = editor
  const nodes = chipContent(state.schema, ids, spaced)
  const { $from } = state.selection
  const tr = closeHistory(state.tr)
  // In a code block a chip would read as code.
  if (placement === 'caret' && !$from.parent.type.spec.code) {
    tr.replaceSelectionWith(nodes[0], false)
    tr.insert(tr.selection.to, nodes.slice(1))
  } else {
    const atStart = placement === 'start'
    const edge = atStart ? state.doc.firstChild : state.doc.lastChild
    const outer = atStart ? 0 : state.doc.content.size
    if (edge?.type.name === 'paragraph') {
      tr.insert(atStart ? 1 : outer - 1, nodes)
    } else {
      tr.insert(outer, state.schema.nodes.paragraph.create(null, nodes))
    }
    if (!atStart) tr.setSelection(Selection.atEnd(tr.doc))
  }
  editor.view.dispatch(tr.scrollIntoView())
}

/** A file's chip to open a draft with. */
export interface DraftChip {
  id: string
  /** Where it sat in the text; without one it leads the draft. */
  offset?: number
}

/**
 * `text` with its chips, as what an unchanged draft is compared with. A chip
 * whose place is inside a code block would read as code, so it leads too.
 */
export function openWithChips(
  schema: Schema,
  text: string,
  chips: readonly DraftChip[],
): OpenedDraft {
  const { doc } = openDraft(schema, text)
  if (chips.length === 0) return { text, doc }
  const map = serializeEditorDoc(doc)
  const leading: string[] = []
  const placed: Array<{ id: string; at: number }> = []
  for (const { id, offset } of chips) {
    const at =
      offset === undefined
        ? null
        : flatToPm(
            map,
            markdownToFlat(
              map,
              serializedMarkdownOffset(text, map.value, offset),
            ),
          )
    if (at === null || doc.resolve(at).parent.type.spec.code) leading.push(id)
    else placed.push({ id, at })
  }
  const { tr } = EditorState.create({ doc })
  // Last first, so the positions before it stay valid.
  for (const { id, at } of placed.reverse()) {
    tr.insert(at, chipContent(schema, [id], false))
  }
  if (leading.length > 0) {
    const nodes = chipContent(schema, leading)
    if (tr.doc.firstChild?.type.name === 'paragraph') tr.insert(1, nodes)
    else tr.insert(0, schema.nodes.paragraph.create(null, nodes))
  }
  return { text, doc: tr.doc }
}

/** Put a draft into the editor as a fresh one: nothing before it can be undone. */
export function loadDraft(editor: Editor, { doc }: OpenedDraft): void {
  editor.view.updateState(
    EditorState.create({
      doc,
      selection: Selection.atEnd(doc),
      plugins: editor.state.plugins,
    }),
  )
}

/** The caret and selection as offsets in the document's own Markdown. */
export function markdownSelection(state: EditorState) {
  const map = serializeEditorDoc(state.doc)
  const at = (pos: number) => flatToMarkdown(map, pmToFlat(map, pos))
  return {
    value: map.value,
    start: at(state.selection.from),
    end: at(state.selection.to),
  }
}

/**
 * Apply an edit worked out on the Markdown (nesting a list item) in one undo
 * step. The document is built again from the new text; the files' chips have
 * no text to be built from, so they are put back at their places.
 */
export function applyMarkdownEdit(
  editor: Editor,
  edit: ComposerListEdit,
): void {
  const { schema, state } = editor
  const { text, chips } = sentDraft(state.doc)
  const { doc } = openDraft(
    schema,
    text.slice(0, edit.start) + edit.replacement + text.slice(edit.end),
  )
  const shift = edit.replacement.length - (edit.end - edit.start)
  const position = (offset: number) => {
    const map = serializeEditorDoc(doc)
    return flatToPm(map, markdownToFlat(map, offset))
  }
  const tr = closeHistory(state.tr)
  tr.replaceWith(0, state.doc.content.size, doc.content)
  tr.setSelection(TextSelection.create(tr.doc, position(edit.cursorAfter)))
  const type = schema.nodes[COMPOSER_ATTACHMENT_NODE]
  // Last first, so the positions before it stay valid.
  for (const { id, offset } of [...chips].reverse()) {
    const at =
      offset >= edit.end ? offset + shift : Math.min(offset, edit.start)
    tr.insert(position(at), type.create({ id }))
  }
  editor.view.dispatch(tr.scrollIntoView())
}

/** The caret to the end of the draft; `line` starts a new one if it must. */
export function caretToEnd(editor: Editor, line: boolean): void {
  const { state } = editor
  const { tr } = state
  const last = state.doc.lastChild
  const empty = last?.type.name === 'paragraph' && last.content.size === 0
  if ((line && !empty) || last?.type.name !== 'paragraph') {
    tr.insert(state.doc.content.size, state.schema.nodes.paragraph.create())
  }
  editor.view.dispatch(tr.setSelection(Selection.atEnd(tr.doc)))
}
