import type { Editor } from '@tiptap/core'
import { TextSelection } from '@tiptap/pm/state'
import {
  flatToMarkdown,
  pmToFlat,
  serializedMarkdownOffset,
} from '@/lib/composer-editor/offsets'
import { draftText, type OpenedDraft } from '@/lib/composer-editor/opened-draft'
import { serializeEditorDoc } from '@/lib/composer-editor/to-markdown'
import type { Dictation, EditorPlace, SavedRange } from '@/lib/composer-place'
import { keepingSelection, positionAt, savedOffset } from './draft'
import { COMPOSER_ATTACHMENT_NODE } from './nodes'
import { insertDraftText } from './paste'
import { insertLine, markPlace } from './place'

/** Where an offset in the saved text is in the editor, behind a chip there. */
function positionOf(editor: Editor, text: string, offset: number): number {
  const { doc } = editor.state
  const map = serializeEditorDoc(doc)
  let at = positionAt(map, serializedMarkdownOffset(text, map.value, offset))
  while (doc.nodeAt(at)?.type.name === COMPOSER_ATTACHMENT_NODE) at += 1
  return at
}

/** The caret or selection, or a stretch of the saved text, for text to come. */
export function holdEditorPlace(
  editor: Editor,
  opened: () => OpenedDraft,
  saved?: SavedRange,
): EditorPlace {
  const place = markPlace(
    editor,
    saved && {
      from: positionOf(editor, saved.text, saved.from),
      to: positionOf(editor, saved.text, saved.to),
    },
  )
  return {
    around: () => place.around(),
    insert(text: string, dictation?: Dictation) {
      const range = place.range()
      const write = () => {
        if (!text.includes('\n')) {
          insertLine(editor, text, range, dictation)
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
      const map = serializeEditorDoc(doc)
      const text = draftText(doc, opened())
      const { from, to } = place.range()
      const at = (pos: number) =>
        savedOffset(text, map.value, flatToMarkdown(map, pmToFlat(map, pos)))
      return { text, from: at(from), to: at(to) }
    },
    release: () => place.release(),
  }
}
