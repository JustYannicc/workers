import type { Editor } from '@tiptap/core'
import { closeHistory } from '@tiptap/pm/history'
import { Fragment, type Node as ProseMirrorNode } from '@tiptap/pm/model'
import { EditorState, Selection, TextSelection } from '@tiptap/pm/state'
import type { ComposerListEdit } from '@/lib/composer-editor/list-continuation'
import {
  flatToMarkdown,
  flatToPm,
  markdownToFlat,
  pmToFlat,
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

function chipContent(
  { schema }: EditorState,
  ids: readonly string[],
): ProseMirrorNode[] {
  const type = schema.nodes[COMPOSER_ATTACHMENT_NODE]
  return ids.flatMap((id) => [type.create({ id }), schema.text(' ')])
}

/** Put chips into the draft: at the caret, or in its first or last line. */
export function insertChips(
  editor: Editor,
  ids: readonly string[],
  placement: ChipPlacement,
): void {
  if (ids.length === 0) return
  const { state } = editor
  const nodes = chipContent(state, ids)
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

/**
 * Open `text` with chips at its head, as a fresh draft: nothing before it can
 * be undone. Returns what an unchanged draft is compared with.
 */
export function loadDraft(
  editor: Editor,
  text: string,
  ids: readonly string[] = [],
): OpenedDraft {
  let { doc } = openDraft(editor.schema, text)
  if (ids.length > 0) {
    const nodes = Fragment.from(chipContent(editor.state, ids))
    const first = doc.firstChild
    doc =
      first?.type.name === 'paragraph'
        ? doc.copy(
            doc.content.replaceChild(
              0,
              first.copy(nodes.append(first.content)),
            ),
          )
        : doc.copy(
            Fragment.from(
              editor.schema.nodes.paragraph.create(null, nodes),
            ).append(doc.content),
          )
  }
  editor.view.updateState(
    EditorState.create({
      doc,
      selection: Selection.atEnd(doc),
      plugins: editor.state.plugins,
    }),
  )
  return { text, doc }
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
