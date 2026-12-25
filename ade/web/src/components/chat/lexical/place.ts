import { $isCodeNode } from '@lexical/code-core'
import { $isListItemNode } from '@lexical/list'
import {
  $createParagraphNode,
  $createRangeSelection,
  $createRangeSelectionFromDom,
  $getRoot,
  $getSelection,
  $isElementNode,
  $isLineBreakNode,
  $isRangeSelection,
  $isTextNode,
  $setSelection,
  createEditor,
  type ElementNode,
  HISTORIC_TAG,
  HISTORY_PUSH_TAG,
  type LexicalEditor,
  type LexicalNode,
  type PointType,
  SKIP_DOM_SELECTION_TAG,
} from 'lexical'
import {
  type EditorPlace,
  type EditorWords,
  markFor,
  type SavedPlace,
  typesOutside,
} from '@/lib/composer-place'
import { $isAttachmentNode } from './AttachmentNode'
import {
  $exportComposerMarkdown,
  $fillComposerMarkdown,
  CHIP_MARK,
} from './composer-markdown'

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

/** `format`: between two styles, the one of the words that are meant. */
function $pointAt(
  flat: Flat,
  offset: number,
  point: PointType,
  format?: number,
): number {
  const block = lastOf(flat.blocks, ({ start }) => start <= offset)
  if (!block) {
    point.set('root', 0, 'element')
    return 0
  }
  const leaves = flat.leaves.filter(({ node }) => block.node.isParentOf(node))
  const at = (leaf: Leaf) =>
    leaf.start <= offset && offset <= leaf.start + leaf.length
  const texts = leaves.flatMap((leaf) =>
    $isTextNode(leaf.node) && leaf.node.isSimpleText() && at(leaf)
      ? [{ node: leaf.node, start: leaf.start }]
      : [],
  )
  const text = texts.find(({ node }) => node.getFormat() === format) ?? texts[0]
  if (text) {
    point.set(text.node.getKey(), offset - text.start, 'text')
    return text.node.getFormat()
  }
  const leaf = lastOf(leaves, at) ?? leaves.at(-1)
  if (!leaf) {
    point.set(block.node.getKey(), 0, 'element')
    return 0
  }
  const parent = leaf.node.getParentOrThrow()
  const index = leaf.node.getIndexWithinParent()
  const before = offset <= leaf.start
  point.set(parent.getKey(), before ? index : index + 1, 'element')
  return 0
}

/** Select a stretch counted in letters, as `$flat` counts them. */
export function $selectLetters(from: number, to = from): void {
  $select($flat(), from, to)
}

/** The selection in the same count, from its first letter to its last. */
export function $selectedLetters(
  selection = $getSelection(),
): [number, number] | null {
  if (!$isRangeSelection(selection)) return null
  const flat = $flat()
  const a = $offsetOf(flat, selection.anchor)
  const b = $offsetOf(flat, selection.focus)
  return a < b ? [a, b] : [b, a]
}

/**
 * The selection the person sees. Lexical hears of a moved caret by an event it
 * can miss; typing goes by the page then, and so does this.
 */
function $selectionOnPage(editor: LexicalEditor) {
  const known = $getSelection()
  const page = window.getSelection()
  const root = editor.getRootElement()
  if (!page || !root?.contains(page.anchorNode)) return known
  if (!root.contains(page.focusNode)) return known
  const seen = $createRangeSelectionFromDom(page, editor)
  // The same place: only Lexical knows a style that was just switched on.
  if (!seen || `${$selectedLetters(seen)}` === `${$selectedLetters(known)}`) {
    return known
  }
  const node = seen.anchor.getNode()
  if ($isTextNode(node)) seen.format = node.getFormat()
  return seen
}

function $select(flat: Flat, from: number, to: number, format?: number) {
  const selection = $createRangeSelection()
  // Without it Lexical would part the styled words it is in.
  selection.format = $pointAt(flat, from, selection.anchor, format)
  $pointAt(flat, to, selection.focus, format)
  $setSelection(selection)
  return selection
}

/** One change of the text: `from` to `to` became `added` letters. */
interface Change {
  from: number
  to: number
  added: number
}

/** The change that typing over `from` to `to` makes, if it is the one made. */
function typedOver(
  was: string,
  is: string,
  from: number,
  to: number,
): Change | null {
  const added = is.length - (was.length - (to - from))
  const fits =
    added >= 0 &&
    was.slice(0, from) === is.slice(0, from) &&
    was.slice(to) === is.slice(from + added)
  return fits ? { from, to, added } : null
}

/**
 * What changed. The letters alone don't tell which of two like ones is new
 * (a space typed before a space), so the caret says it where it can.
 */
function changeOf(
  was: string,
  is: string,
  caretWas: readonly [number, number] | null,
  caretIs: readonly [number, number] | null,
): Change {
  if (caretWas) {
    const typed = typedOver(was, is, caretWas[0], caretWas[1])
    if (typed) return typed
  }
  const gone = was.length - is.length
  if (caretIs && gone > 0) {
    const deleted = typedOver(was, is, caretIs[0], caretIs[0] + gone)
    if (deleted) return deleted
  }
  const shared = Math.min(was.length, is.length)
  let from = 0
  while (from < shared && was[from] === is[from]) from += 1
  let same = 0
  while (
    same < shared - from &&
    was[was.length - 1 - same] === is[is.length - 1 - same]
  ) {
    same += 1
  }
  return { from, to: was.length - same, added: is.length - same - from }
}

/**
 * Where `position` is when only files came or went, several at once (a pasted
 * prompt whose files could not be had): behind the same letter, and behind the
 * files that still follow it, if it was behind one.
 */
function amongFiles(was: string, is: string, position: number): number | null {
  const letters = (text: string) => text.replaceAll(CHIP_MARK, '')
  if (letters(was) !== letters(is)) return null
  let left = letters(was.slice(0, position)).length
  const behindFile = was[position - 1] === CHIP_MARK
  let at = 0
  while (at < is.length && (left > 0 || (behindFile && is[at] === CHIP_MARK))) {
    if (is[at] !== CHIP_MARK) left -= 1
    at += 1
  }
  return at
}

/** Behind what was put at `position`; `before` it for the end of a selection. */
function follow(position: number, change: Change, before = false): number {
  const { from, to, added } = change
  if (position < from || (before && position === from)) return position
  if (position > to || (position === to && !(before && from === to))) {
    return position + added - (to - from)
  }
  return before ? from : from + added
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

/** What is written on either side of `offset` once something stands there. */
function writtenAround(
  editor: LexicalEditor,
  offset: number,
  format?: number,
): { before: string; after: string } {
  // Cleared, and nothing loaded yet: a copy must not be that empty.
  if (editor.getEditorState().read(() => $getRoot().isEmpty())) {
    return { before: '', after: '' }
  }
  const mark = markFor(editor.getEditorState().read(() => $flat().text))
  const copy = copyOf(editor)
  copy.setEditorState(
    copy.parseEditorState(JSON.stringify(editor.getEditorState().toJSON())),
  )
  copy.update(
    () => void $select($flat(), offset, offset, format).insertText(mark),
    { discrete: true },
  )
  const [before, after = ''] = copy
    .getEditorState()
    .read(() => $exportComposerMarkdown())
    .split(mark)
  return { before, after }
}

/** And the way back, for the editor that opened that text. */
function readBack(
  editor: LexicalEditor,
  flat: Flat,
  { before, after }: { before: string; after: string },
  behind: ReadonlySet<string>,
): { at: number; format: number } | null {
  const mark = markFor(before + after)
  const copy = copyOf(editor)
  copy.update(() => $fillComposerMarkdown(before + mark + after), {
    discrete: true,
  })
  const found = copy.getEditorState().read(() => {
    const { text, leaves } = $flat()
    const at = text.indexOf(mark)
    const leaf = leaves.find(
      ({ start, length }) => start <= at && at < start + length,
    )
    const format = $isTextNode(leaf?.node) ? leaf.node.getFormat() : 0
    return at < 0 ? null : { at, format }
  })
  if (!found) return null
  let { at } = found
  // The saved text has no letter for a chip.
  for (const { node, start } of flat.leaves) {
    if (!$isAttachmentNode(node)) continue
    if (start < at || (start === at && !behind.has(node.getId()))) at += 1
  }
  return at <= flat.text.length ? { at, format: found.format } : null
}

/** Where words that were put in are after `change`: with what replaces them whole. */
function followWords({ from, to }: Range, change: Change): Range {
  // Words that begin the same or end the same are only changed in between.
  const start = change.to > from ? Math.min(from, change.from) : null
  const end = follow(to, change, change.from === change.to)
  return {
    from: start ?? follow(from, change),
    to: change.from < to && change.to >= to ? change.from + change.added : end,
  }
}

interface Range {
  from: number
  to: number
}

/**
 * Writes spoken words over a stretch and answers where they end. `follows`:
 * whether the caret, from its first letter to its last, goes behind them.
 */
type Write = (
  words: string,
  at: Range,
  follows: (first: number, last: number, length: number) => boolean,
) => number

function writer(editor: LexicalEditor, format?: number): Write {
  return (words, at, follows) => {
    const elsewhere = typesOutside(editor.getRootElement())
    let end = at.from
    editor.update(
      () => {
        const root = $getRoot()
        if (root.isEmpty()) root.append($createParagraphNode())
        const flat = $flat()
        const selection = $selectionOnPage(editor)
        const caret = $isRangeSelection(selection)
          ? {
              anchor: $offsetOf(flat, selection.anchor),
              focus: $offsetOf(flat, selection.focus),
            }
          : null
        const [first, last] = $selectedLetters(selection) ?? [0, 0]
        const followed = !caret || follows(first, last, flat.text.length)
        const place = $select(flat, at.from, at.to, format)
        if (isCodeAt(flat, at.from)) place.insertRawText(words)
        else {
          const block = lastOf(flat.blocks, ({ start }) => start <= at.from)
          const listed = $isListItemNode(block?.node)
          // A quote is plain text here, so each line needs its mark.
          const lead = listed
            ? ''
            : (/^(?:[ \t]*>[ \t]?)+/.exec(
                flat.text.slice(block?.start ?? 0, at.from),
              )?.[0] ?? '')
          // An empty item or quoted line would end the list.
          const lines = words.split(listed || lead ? /\n+/ : '\n')
          lines.forEach((line, index) => {
            const current = $getSelection()
            if (!$isRangeSelection(current)) return
            if (index > 0) current.insertParagraph()
            const next = $getSelection()
            const text = index > 0 ? lead + line : line
            if (text && $isRangeSelection(next)) next.insertText(text)
          })
        }
        const now = $flat()
        const added = now.text.length - flat.text.length
        end = at.to + added
        if (followed || !caret) return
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
    return end
  }
}

/** Follow words that were put in, and swap them, until they are changed. */
function putWords(
  editor: LexicalEditor,
  write: Write,
  text: string,
  range: Range,
): EditorWords {
  let at = range
  const read = () => editor.getEditorState().read(() => $flat().text)
  let whole = read()
  const shown = () => whole.slice(at.from, at.to)
  const wordings = new Map([[shown(), text]])
  const now = () => (at.to > at.from ? (wordings.get(shown()) ?? null) : null)
  // Undo and redo go back to exactly these drafts. Their letters alone would
  // not tell an "uh" that comes back from one the person typed.
  const states = [{ whole, at }]
  const listen = () =>
    editor.registerUpdateListener(({ editorState, prevEditorState, tags }) => {
      const next = editorState.read(() => $flat().text)
      if (next === whole) return
      const known = tags.has(HISTORIC_TAG)
        ? lastOf(states, (state) => state.whole === next)
        : undefined
      if (known) {
        at = known.at
        whole = next
        return
      }
      const change = changeOf(
        whole,
        next,
        prevEditorState.read($selectedLetters),
        editorState.read($selectedLetters),
      )
      at = followWords(at, change)
      whole = next
    })
  let stop = listen()
  return {
    text: now,
    replace(next) {
      if (now() === null) return
      stop()
      states.push({ whole, at })
      const { from, to } = at
      const end = write(next, at, (first, last) => first >= from && last <= to)
      at = { from, to: end }
      whole = read()
      wordings.set(shown(), next)
      states.push({ whole, at })
      stop = listen()
    },
    release: () => stop(),
  }
}

/** The caret or selection, or a place in the saved text, for text to come. */
export function holdLexicalPlace(
  editor: LexicalEditor,
  saved?: SavedPlace | null,
): EditorPlace {
  const read = <T>(run: (flat: Flat) => T) =>
    editor.getEditorState().read(() => run($flat()))
  const marked = editor.read(() => {
    const flat = $flat()
    const end = flat.text.length
    if (saved !== undefined) {
      const [start, stop] = saved
        ? [saved.start, saved.end].map((each) =>
            readBack(editor, flat, each, saved.behind),
          )
        : []
      return start && stop
        ? { text: flat.text, from: start.at, to: stop.at, format: start.format }
        : { text: flat.text, from: end, to: end, format: undefined }
    }
    const selection = $selectionOnPage(editor)
    const [from, to] = $selectedLetters(selection) ?? [end, end]
    const format = $isRangeSelection(selection) ? selection.format : undefined
    return { text: flat.text, from, to, format }
  })
  const { format } = marked
  let { text, from, to } = marked
  // A select-all is mostly left over from a copy: nobody wants it replaced.
  const whole = to > from && from === 0 && to === text.length
  if (whole) from = to
  const taken = text.slice(from, to)
  const stop = editor.registerUpdateListener(
    ({ editorState, prevEditorState }) => {
      const next = editorState.read(() => $flat().text)
      if (next === text) return
      const change = changeOf(
        text,
        next,
        prevEditorState.read($selectedLetters),
        editorState.read($selectedLetters),
      )
      const caret = from === to
      const start = amongFiles(text, next, from) ?? follow(from, change)
      to = caret
        ? start
        : Math.max(
            start,
            amongFiles(text, next, to) ?? follow(to, change, true),
          )
      from = start
      text = next
    },
  )
  const range = () =>
    text.slice(from, to) === taken ? { from, to } : { from: to, to }

  return {
    alive: () => editor.getRootElement() !== null,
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
      const put = writer(editor, format)
      // The caret goes along only for who left it there.
      const end = put(words, at, (first, last, length) =>
        whole
          ? first === 0 && last === length && last > 0
          : first === from && last === to,
      )
      return putWords(editor, put, words, { from: at.from, to: end })
    },
    saved() {
      const at = range()
      return {
        text: editor.getEditorState().read(() => $exportComposerMarkdown()),
        start: writtenAround(editor, at.from, format),
        end: writtenAround(editor, at.to, format),
        behind: read(
          (flat) =>
            new Set(
              flat.leaves.flatMap(({ node, start }) =>
                start >= at.to && $isAttachmentNode(node) ? [node.getId()] : [],
              ),
            ),
        ),
      }
    },
    release: stop,
  }
}
