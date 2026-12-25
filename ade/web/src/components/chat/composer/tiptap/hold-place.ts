import type { Editor } from '@tiptap/core'
import type { Mark, Node as ProseMirrorNode } from '@tiptap/pm/model'
import { TextSelection } from '@tiptap/pm/state'
import {
  draftText,
  type OpenedDraft,
  openDraft,
} from '@/lib/composer-editor/opened-draft'
import { serializeEditorDoc } from '@/lib/composer-editor/to-markdown'
import {
  type Dictation,
  type EditorPlace,
  markFor,
  type SavedPlace,
} from '@/lib/composer-place'
import { keepingSelection } from './draft'
import { COMPOSER_ATTACHMENT_NODE } from './nodes'
import { insertDraftText } from './paste'
import { inlineAt, insertLines, markPlace, takesLines } from './place'

/** What is written on either side of `from` to `to` once a word stands there. */
function writtenAround(
  { state }: Editor,
  at: number,
  marks: readonly Mark[],
): { before: string; after: string } {
  const { schema } = state
  const mark = markFor(serializeEditorDoc(state.doc).value)
  const doc = state.tr.insert(at, schema.text(mark, marks)).doc
  const [before, after = ''] = serializeEditorDoc(doc).value.split(mark)
  return { before, after }
}

/** Where `at` is in `doc`, and the style of the words there. */
function readBack(
  doc: ProseMirrorNode,
  { before, after }: { before: string; after: string },
  behind: ReadonlySet<string>,
): { pos: number; marks: readonly Mark[] } | null {
  let found: { pos: number; marks: readonly Mark[] } | null = null
  const mark = markFor(before + after)
  openDraft(doc.type.schema, before + mark + after).doc.descendants(
    (node, pos) => {
      const at = node.text?.indexOf(mark) ?? -1
      if (at >= 0) found = { pos: pos + at, marks: node.marks }
    },
  )
  if (!found) return null
  let { pos } = found as { pos: number }
  // The text has no letter for a chip.
  doc.descendants((node, chip) => {
    if (node.type.name !== COMPOSER_ATTACHMENT_NODE) return
    if (chip < pos || (chip === pos && !behind.has(node.attrs.id))) pos += 1
  })
  return pos <= doc.content.size
    ? { pos, marks: (found as { marks: readonly Mark[] }).marks }
    : null
}

/** The caret or selection, or a place in the saved text, for text to come. */
export function holdEditorPlace(
  editor: Editor,
  opened: () => OpenedDraft,
  saved?: SavedPlace | null,
): EditorPlace {
  const { state } = editor
  const end = TextSelection.atEnd(state.doc).from
  const read =
    saved &&
    ([saved.start, saved.end].map((each) =>
      readBack(state.doc, each, saved.behind),
    ) as Array<ReturnType<typeof readBack>>)
  const place = markPlace(
    editor,
    saved === undefined
      ? undefined
      : {
          from: read?.[0] && read[1] ? read[0].pos : end,
          to: read?.[0] && read[1] ? read[1].pos : end,
          marks: read?.[0]?.marks,
        },
  )
  return {
    alive: () => !editor.isDestroyed,
    around: () => place.around(),
    insert(text: string, dictation?: Dictation) {
      const range = place.range()
      const write = () => {
        if (!text.includes('\n') || !takesLines(editor, range.from)) {
          insertLines(editor, text, range, place.marksAt(range), dictation)
          return
        }
        const { tr } = editor.state
        editor.view.dispatch(
          tr.setSelection(TextSelection.create(tr.doc, range.from, range.to)),
        )
        insertDraftText(editor, text, dictation ? { dictation } : {})
      }
      // The caret goes along only for who left it there.
      if (place.followed()) write()
      else keepingSelection(editor, write)
    },
    saved() {
      const { doc } = editor.state
      const { from, to } = place.range()
      const marks = place.marksAt({ from, to })
      const behind = new Set<string>()
      doc.nodesBetween(to, doc.content.size, (node, pos) => {
        if (node.type.name === COMPOSER_ATTACHMENT_NODE && pos >= to) {
          behind.add(node.attrs.id)
        }
      })
      return {
        text: draftText(doc, opened()),
        start: writtenAround(editor, inlineAt(doc, from), marks),
        end: writtenAround(editor, inlineAt(doc, to), marks),
        behind,
      }
    },
    release: () => place.release(),
  }
}
