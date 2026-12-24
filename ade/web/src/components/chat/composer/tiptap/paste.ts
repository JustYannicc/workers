// Copyright (c) 2026 T3 Tools Inc. MIT License, see ade/THIRD_PARTY_NOTICES.md.
// Changed for ADE.

import type { Editor, JSONContent } from '@tiptap/core'
import { Fragment, type Node as ProseMirrorNode, Slice } from '@tiptap/pm/model'
import { NodeSelection, TextSelection } from '@tiptap/pm/state'
import { buildTiptapContent } from '@/lib/composer-editor/from-markdown'
import { renumberFollowingItems } from '@/lib/composer-editor/list-commands'
import { collapseShownMarkdownSource } from '@/lib/composer-editor/markdown-source-edits'
import { MARKDOWN_SOURCE_MARK } from '@/lib/composer-editor/rich-text'
import { findComposerTokens } from '@/lib/composer-editor/tokens'
import { markAsClipboardEdit } from '@/lib/composer-editor/undo-grouping'
import { isInCodeBlock } from './code-position'
import { hasAncestor } from './input-rules'
import { listToPaste } from './paste-list'

/** The plain text of a paste or drop. A leading BOM is not content. */
export function pastedText(data: Pick<DataTransfer, 'getData'>): string {
  return data
    .getData('text/plain')
    .replace(/^\uFEFF/, '')
    .replace(/\r\n?/g, '\n')
}

function listJsonAtCaret(
  editor: Editor,
  blocks: JSONContent[],
): JSONContent | undefined {
  const { $from } = editor.state.selection
  if ($from.parentOffset !== 0 || $from.depth < 3) return undefined
  const item = $from.node(-1)
  if (!['listItem', 'taskItem'].includes(item.type.name)) return undefined
  return listToPaste(blocks, $from.node(-2), item)
}

/**
 * Insert `text` at the caret as one undo step, read the way a draft is:
 * lists, code blocks and tokens become what they look like in the composer.
 * Into code it goes as it is.
 */
export function insertDraftText(editor: Editor, text: string): void {
  if (!text) return
  const { view } = editor
  const { selection, schema } = view.state
  const { $from } = selection
  const source = schema.marks[MARKDOWN_SOURCE_MARK]
  const literal =
    isInCodeBlock(view.state) ||
    // Shown Markdown source is read when the caret leaves it.
    (source?.isInSet($from.marks()) &&
      !text.includes('\n') &&
      findComposerTokens(text).length === 0)
  if (literal) {
    view.dispatch(
      markAsClipboardEdit(
        view.state.tr.insertText(text, selection.from, selection.to),
        'paste',
      ).scrollIntoView(),
    )
    return
  }
  const nested = ['listItem', 'taskItem', 'blockquote'].some((name) =>
    hasAncestor($from, name),
  )
  const list = listJsonAtCaret(
    editor,
    buildTiptapContent(text) as JSONContent[],
  )
  const blocks = buildTiptapContent(text, { blocks: !nested }) as JSONContent[]
  editor
    .chain()
    .command(({ tr }) => {
      markAsClipboardEdit(tr, 'paste')
      return true
    })
    // Pasted chips and lines would split shown Markdown, so it is read first.
    .command(collapseShownMarkdownSource)
    .command(({ tr }) => {
      if (list) {
        // Open edges join the first item to the caret's item, the last to the rest of it.
        const $at = tr.selection.$from
        const listPos = $at.before(-2)
        const node = schema.nodeFromJSON(list)
        tr.replaceSelection(Slice.maxOpen(Fragment.from(node)))
        if (node.type.name === 'orderedList') {
          renumberFollowingItems(
            tr,
            listPos,
            $at.index(-2),
            String($at.node(-1).attrs.marker),
          )
        }
        return true
      }
      const nodes = blocks.map((block) => schema.nodeFromJSON(block))
      // Open paragraph edges join the caret's line and the text after it, as typed lines do.
      const open = (node: ProseMirrorNode) =>
        node.type.name === 'paragraph' ? 1 : 0
      tr.replaceSelection(
        new Slice(
          Fragment.from(nodes),
          open(nodes[0]),
          open(nodes[nodes.length - 1]),
        ),
      )
      return true
    })
    .command(({ tr }) => {
      // After a pasted rule the caret moves on, or the next key would replace it.
      const { selection: at } = tr
      if (!(at instanceof NodeSelection) || !at.node.isBlock) return true
      if (!tr.doc.resolve(at.to).nodeAfter?.isTextblock) {
        tr.insert(at.to, schema.nodes.paragraph.create())
      }
      tr.setSelection(TextSelection.create(tr.doc, at.to + 1))
      return true
    })
    .scrollIntoView()
    .run()
}
