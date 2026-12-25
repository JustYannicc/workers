import { $isCodeNode } from '@lexical/code-core'
import {
  $createRangeSelection,
  $getRoot,
  $getSelection,
  $isElementNode,
  $isLineBreakNode,
  $isRangeSelection,
  $isTextNode,
  $setSelection,
  createEditor,
  type ElementNode,
  HISTORY_PUSH_TAG,
  type LexicalEditor,
  type LexicalNode,
  type PointType,
  SKIP_DOM_SELECTION_TAG,
} from 'lexical'
import {
  type EditorPlace,
  type SavedRange,
  typesOutside,
} from '@/lib/composer-place'
import { $isAttachmentNode } from './AttachmentNode'
import {
  $exportComposerMarkdown,
  $fillComposerMarkdown,
  CHIP_MARK,
} from './composer-markdown'

/** Stands at the place while a copy of the draft is written out or read. */
const PLACE_MARK = '\uE001'

const lastOf = <T>(list: readonly T[], fits: (each: T) => boolean) =>
  [...list].reverse().find(fits)

interface Leaf {
  node: LexicalNode
  start: number
  length: number
}

/**
 * The draft as one string, a line per block and a chip as one letter: what a
 * place is counted in, since Lexical's own points die with their nodes.
 */
interface Flat {
  text: string
  leaves: Leaf[]
  blocks: Array<{ node: ElementNode; start: number }>
}

function $flat(): Flat {
  const flat: Flat = { text: '', leaves: [], blocks: [] }
  const visit = (node: LexicalNode) => {
    if ($isElementNode(node)) {
      const children = node.getChildren()
      const line =
        !node.isInline() &&
        (children.length === 0 ||
          children.some((child) => !$isElementNode(child) || child.isInline()))
      if (line) {
        if (flat.blocks.length > 0) flat.text += '\n'
        flat.blocks.push({ node, start: flat.text.length })
      }
      children.forEach(visit)
      return
    }
    const text = $isAttachmentNode(node)
      ? CHIP_MARK
      : $isLineBreakNode(node)
        ? '\n'
        : node.getTextContent()
    flat.leaves.push({ node, start: flat.text.length, length: text.length })
    flat.text += text
  }
  $getRoot().getChildren().forEach(visit)
  return flat
}

function $offsetOf(flat: Flat, point: PointType): number {
  const node = point.getNode()
  const leaf = flat.leaves.find((each) => each.node.is(node))
  if (leaf) return leaf.start + Math.min(point.offset, leaf.length)
  if (!$isElementNode(node)) return flat.text.length
  const child = node.getChildAtIndex(point.offset)
  const inside = (parent: LexicalNode) => (each: { node: LexicalNode }) =>
    each.node.is(parent) || parent.isParentOf(each.node)
  if (child) {
    const first =
      flat.leaves.find(inside(child)) ?? flat.blocks.find(inside(child))
    if (first) return first.start
  }
  const last = lastOf(flat.leaves, inside(node))
  if (last) return last.start + last.length
  return flat.blocks.find(inside(node))?.start ?? flat.text.length
}

function $pointAt(flat: Flat, offset: number, point: PointType): void {
  const block = lastOf(flat.blocks, ({ start }) => start <= offset)
  if (!block) {
    point.set('root', 0, 'element')
    return
  }
  const leaves = flat.leaves.filter(({ node }) => block.node.isParentOf(node))
  const at = (leaf: Leaf) =>
    leaf.start <= offset && offset <= leaf.start + leaf.length
  const text = leaves.find(
    (leaf) => $isTextNode(leaf.node) && leaf.node.isSimpleText() && at(leaf),
  )
  if (text) {
    point.set(text.node.getKey(), offset - text.start, 'text')
    return
  }
  const leaf = lastOf(leaves, at) ?? leaves.at(-1)
  if (!leaf) {
    point.set(block.node.getKey(), 0, 'element')
    return
  }
  const parent = leaf.node.getParentOrThrow()
  const index = leaf.node.getIndexWithinParent()
  const before = offset <= leaf.start
  point.set(parent.getKey(), before ? index : index + 1, 'element')
}

/** Select a stretch counted in letters, as `$flat` counts them. */
export function $selectLetters(from: number, to = from): void {
  $select($flat(), from, to)
}

/** The selection in the same count, from its first letter to its last. */
export function $selectedLetters(): [number, number] | null {
  const selection = $getSelection()
  if (!$isRangeSelection(selection)) return null
  const flat = $flat()
  const a = $offsetOf(flat, selection.anchor)
  const b = $offsetOf(flat, selection.focus)
  return a < b ? [a, b] : [b, a]
}

function $select(flat: Flat, from: number, to: number) {
  const selection = $createRangeSelection()
  $pointAt(flat, from, selection.anchor)
  $pointAt(flat, to, selection.focus)
  $setSelection(selection)
  return selection
}

/** Where `position` in `before` is in `after`: behind what was put there. */
function follow(before: string, after: string, position: number): number {
  const shared = Math.min(before.length, after.length)
  let prefix = 0
  while (prefix < shared && before[prefix] === after[prefix]) prefix += 1
  let suffix = 0
  while (
    suffix < shared - prefix &&
    before[before.length - 1 - suffix] === after[after.length - 1 - suffix]
  ) {
    suffix += 1
  }
  if (position < prefix) return position
  if (position >= before.length - suffix) {
    return position + after.length - before.length
  }
  return after.length - suffix
}

const isCodeAt = (flat: Flat, offset: number) =>
  $isCodeNode(lastOf(flat.blocks, ({ start }) => start <= offset)?.node)

/** An editor nobody sees, with the same kinds of nodes. */
function copyOf(editor: LexicalEditor): LexicalEditor {
  return createEditor({
    namespace: 'iii-chat-place',
    nodes: [...editor._nodes.values()].map(({ klass }) => klass),
    onError: (error) => {
      throw error
    },
  })
}

/** Where `offset` in `flat` is in the text the draft is saved as. */
function savedOffsets(
  editor: LexicalEditor,
  text: string,
  offsets: number[],
): number[] {
  try {
    const state = JSON.stringify(editor.getEditorState().toJSON())
    return offsets.map((offset) => {
      const copy = copyOf(editor)
      copy.setEditorState(copy.parseEditorState(state))
      copy.update(
        () => void $select($flat(), offset, offset).insertText(PLACE_MARK),
        { discrete: true },
      )
      const at = copy
        .getEditorState()
        .read(() => $exportComposerMarkdown())
        .indexOf(PLACE_MARK)
      return at < 0 ? text.length : at
    })
  } catch {
    return offsets.map(() => text.length)
  }
}

/** And the way back, for the editor that opened that text. */
function flatOffset(
  editor: LexicalEditor,
  flat: string,
  { text }: SavedRange,
  offset: number,
): number {
  let letters: number
  try {
    const copy = copyOf(editor)
    copy.update(
      () =>
        $fillComposerMarkdown(
          text.slice(0, offset) + PLACE_MARK + text.slice(offset),
        ),
      { discrete: true },
    )
    letters = copy.getEditorState().read(() => $flat().text.indexOf(PLACE_MARK))
  } catch {
    letters = -1
  }
  if (letters < 0) return flat.length
  // The saved text has no letter for a chip: the place is behind one there.
  let at = 0
  while (at < flat.length && (letters > 0 || flat[at] === CHIP_MARK)) {
    if (flat[at] !== CHIP_MARK) letters -= 1
    at += 1
  }
  return at
}

/** The caret or selection, or a stretch of the saved text, for text to come. */
export function holdLexicalPlace(
  editor: LexicalEditor,
  saved?: SavedRange,
): EditorPlace {
  const read = <T>(run: (flat: Flat) => T) =>
    editor.getEditorState().read(() => run($flat()))
  let { text, from, to } = read((flat) => {
    const end = flat.text.length
    if (saved) {
      return {
        text: flat.text,
        from: flatOffset(editor, flat.text, saved, saved.from),
        to: flatOffset(editor, flat.text, saved, saved.to),
      }
    }
    const [start, stop] = $selectedLetters() ?? [end, end]
    return { text: flat.text, from: start, to: stop }
  })
  // A select-all is mostly left over from a copy: nobody wants it replaced.
  const whole = to > from && from === 0 && to === text.length
  if (whole) from = to
  const taken = text.slice(from, to)
  const stop = editor.registerUpdateListener(({ editorState }) => {
    const next = editorState.read(() => $flat().text)
    if (next === text) return
    const caret = from === to
    from = follow(text, next, from)
    // Typed right behind a selection is no part of it.
    to = caret
      ? from
      : Math.max(
          from,
          next.length - follow(mirror(text), mirror(next), text.length - to),
        )
    text = next
  })
  const range = () =>
    text.slice(from, to) === taken ? { from, to } : { from: to, to }

  return {
    around() {
      const at = range()
      return {
        before: text.slice(0, at.from),
        after: text.slice(at.to),
        code: read((flat) => isCodeAt(flat, at.from)),
      }
    },
    insert(words) {
      const at = range()
      const elsewhere = typesOutside(editor.getRootElement())
      editor.update(
        () => {
          const flat = $flat()
          const selection = $getSelection()
          const caret = $isRangeSelection(selection)
            ? {
                anchor: $offsetOf(flat, selection.anchor),
                focus: $offsetOf(flat, selection.focus),
              }
            : null
          // The caret goes along only for who left it there.
          const followed =
            !caret ||
            whole ||
            (Math.min(caret.anchor, caret.focus) === from &&
              Math.max(caret.anchor, caret.focus) === to)
          const place = $select(flat, at.from, at.to)
          if (isCodeAt(flat, at.from)) place.insertRawText(words)
          else {
            words.split('\n').forEach((line, index) => {
              const current = $getSelection()
              if (!$isRangeSelection(current)) return
              if (index > 0) current.insertParagraph()
              const next = $getSelection()
              if (line && $isRangeSelection(next)) next.insertText(line)
            })
          }
          if (followed || !caret) return
          const now = $flat()
          const added = now.text.length - flat.text.length
          const moved = (offset: number) =>
            offset <= at.from ? offset : Math.max(offset, at.to) + added
          const back = $createRangeSelection()
          $pointAt(now, moved(caret.anchor), back.anchor)
          $pointAt(now, moved(caret.focus), back.focus)
          $setSelection(back)
        },
        {
          discrete: true,
          // Drawing the caret would take the keyboard from another field.
          tag: elsewhere
            ? [HISTORY_PUSH_TAG, SKIP_DOM_SELECTION_TAG]
            : HISTORY_PUSH_TAG,
        },
      )
    },
    saved() {
      const at = range()
      const out = editor.getEditorState().read(() => $exportComposerMarkdown())
      const [start, end] = savedOffsets(
        editor,
        out,
        at.from === at.to ? [at.from] : [at.from, at.to],
      )
      return { text: out, from: start, to: end ?? start }
    },
    release: stop,
  }
}

const mirror = (text: string) => [...text].reverse().join('')
