import { type Editor, Extension } from '@tiptap/core'
import { Mark, type Node as ProseMirrorNode } from '@tiptap/pm/model'
import {
  type EditorState,
  Plugin,
  PluginKey,
  Selection,
  TextSelection,
  type Transaction,
} from '@tiptap/pm/state'
import { renumberFollowingItems } from '@/lib/composer-editor/list-commands'
import { collapseShownMarkdownSource } from '@/lib/composer-editor/markdown-source-edits'
import { MARKDOWN_SOURCE_MARK } from '@/lib/composer-editor/rich-text'
import { markAsClipboardEdit } from '@/lib/composer-editor/undo-grouping'
import type { Dictation, PlaceAround } from '@/lib/composer-place'

/** Marked stretches of the draft, by number; a caret is an empty one. */
export type Places = ReadonlyMap<
  number,
  { readonly from: number; readonly to: number }
>

const PLACES = new PluginKey<Places>('composerPlaces')
const DICTATED = 'composerDictated'

/** What the recogniser heard, when `tr` is dictation. */
export function dictationIn(tr: Transaction): Dictation | undefined {
  return tr.getMeta(DICTATED)
}

export function markAsDictation(tr: Transaction, dictation: Dictation): void {
  tr.setMeta(DICTATED, dictation)
}

export const placesOf = (state: EditorState): Places =>
  PLACES.getState(state) ?? new Map()

export function setPlaces(tr: Transaction, places: Places): Transaction {
  return tr.setMeta(PLACES, places)
}

/** Keeps each marked place where it is in the words while they change. */
export const ComposerPlacesExtension = Extension.create({
  name: 'composer-places',
  addProseMirrorPlugins: () => [
    new Plugin<Places>({
      key: PLACES,
      state: {
        init: () => new Map(),
        apply: (tr, places) => {
          const set: Places | undefined = tr.getMeta(PLACES)
          if (set) return set
          if (!tr.docChanged || places.size === 0) return places
          return new Map(
            [...places].map(([id, { from, to }]) => {
              // What is typed at the caret stays before the place.
              const start = tr.mapping.map(from, 1)
              const end = from === to ? start : tr.mapping.map(to, -1)
              return [id, { from: Math.min(start, end), to: end }]
            }),
          )
        },
      },
    }),
  ],
})

/** A chip or a mention counts as one letter. */
const words = (doc: ProseMirrorNode, from: number, to: number) =>
  doc.textBetween(from, to, '\n', '\uFFFC')

/** `pos`, or the nearest place in a line: a place can end up between two. */
export function inlineAt(doc: ProseMirrorNode, pos: number): number {
  const $pos = doc.resolve(Math.min(pos, doc.content.size))
  return $pos.parent.inlineContent ? $pos.pos : Selection.near($pos, -1).from
}

let numbered = 0

interface Range {
  from: number
  to: number
}

export interface MarkedPlace {
  /** The selection it was marked with is gone or changed: behind it. */
  range(): Range
  around(): PlaceAround
  /** The style of what goes there. */
  marksAt(range: Range): readonly Mark[]
  /** The caret is still where it was marked. */
  followed(): boolean
  release(): void
}

export function markPlace(
  editor: Editor,
  given?: Range & { marks?: readonly Mark[] },
): MarkedPlace {
  const { doc, selection, storedMarks } = editor.state
  const { from, to } = given ?? selection
  const taken = words(doc, from, to)
  // A select-all is mostly left over from a copy: nobody wants it replaced.
  const whole = taken !== '' && taken === words(doc, 0, doc.content.size)
  const start = whole ? TextSelection.atEnd(doc).from : inlineAt(doc, from)
  const range =
    whole || taken === ''
      ? { from: start, to: start }
      : { from: start, to: inlineAt(doc, to) }
  // Beside styled words one position is two places, told apart by the style.
  const style =
    given?.marks ??
    (whole || !selection.empty
      ? doc.resolve(range.from).marks()
      : (storedMarks ?? selection.$from.marks()))
  numbered += 1
  const id = numbered
  const change = (next: (places: Map<number, Range>) => void) => {
    if (editor.isDestroyed) return
    const places = new Map(placesOf(editor.state))
    next(places)
    editor.view.dispatch(setPlaces(editor.state.tr, places))
  }
  change((places) => places.set(id, range))
  const kept = whole ? '' : taken
  const now = (): Range => {
    const { doc: current } = editor.state
    const at = placesOf(editor.state).get(id)
    if (!at) {
      const { from: end } = TextSelection.atEnd(current)
      return { from: end, to: end }
    }
    const first = inlineAt(current, at.from)
    return {
      from: first,
      to: at.to === at.from ? first : inlineAt(current, at.to),
    }
  }
  const rangeNow = (): Range => {
    const at = now()
    const same = words(editor.state.doc, at.from, at.to) === kept
    return same ? at : { from: at.to, to: at.to }
  }
  return {
    range: rangeNow,
    around() {
      const { from: before, to: after } = rangeNow()
      const { doc: current } = editor.state
      return {
        before: words(current, 0, before),
        after: words(current, after, current.content.size),
        code: current.resolve(before).parent.type.spec.code === true,
      }
    },
    marksAt({ from: at, to: until }) {
      const { doc: current } = editor.state
      const $at = current.resolve(at)
      if (at !== until) return $at.marksAcross(current.resolve(until)) ?? []
      const beside = [$at.nodeBefore, $at.nodeAfter].some((node) =>
        Mark.sameSet(node?.marks ?? Mark.none, style),
      )
      return beside ? style : $at.marks()
    },
    followed() {
      const { selection: caret, doc: current } = editor.state
      if (whole) {
        const all = words(current, 0, current.content.size)
        return all !== '' && words(current, caret.from, caret.to) === all
      }
      const at = now()
      return (
        words(current, 0, caret.from) === words(current, 0, at.from) &&
        words(current, 0, caret.to) === words(current, 0, at.to)
      )
    },
    release: () => change((places) => places.delete(id)),
  }
}

const itemAt = ({ $from }: Selection) =>
  $from.depth > 1 && ['listItem', 'taskItem'].includes($from.node(-1).type.name)
    ? $from.node(-1).type.name
    : null

/** Lines there are read as a draft is; in a list or quote they go on with it. */
export function takesLines({ state }: Editor, at: number): boolean {
  const $at = state.doc.resolve(at)
  if ($at.parent.type.spec.code) return false
  for (let { depth } = $at; depth > 0; depth -= 1) {
    const { name } = $at.node(depth).type
    if (['listItem', 'taskItem', 'blockquote'].includes(name)) return false
  }
  return true
}

/** The caret behind a line that `tr` breaks there, in a list with its numbers. */
function breakLine(tr: Transaction): void {
  const { $from } = tr.selection
  const item = itemAt(tr.selection)
  tr.split($from.pos, item ? 2 : 1)
  const at = Selection.near(tr.doc.resolve($from.pos + 1), 1).from
  tr.setSelection(TextSelection.create(tr.doc, at))
  if (!item) return
  const $at = tr.doc.resolve(at)
  const list = $at.node(-2)
  const index = $at.index(-2)
  if (item === 'taskItem' && $at.node(-1).attrs.checked) {
    tr.setNodeAttribute($at.before(-1), 'checked', false)
  }
  const { marker } = list.child(index - 1).attrs
  if (list.type.name === 'orderedList' && typeof marker === 'string') {
    renumberFollowingItems(tr, $at.before(-2), index - 1, marker)
  }
}

/** Spoken words in the style of the place; its lines stay in the list or quote. */
export function insertLines(
  editor: Editor,
  text: string,
  { from, to }: Range,
  marks: readonly Mark[],
  dictation?: Dictation,
): void {
  const code = editor.state.doc.resolve(from).parent.type.spec.code === true
  // An empty item would end the list, as Enter in one does.
  const lines = code ? [text] : text.split(/\n+/)
  const { schema } = editor.state
  editor
    .chain()
    .command(({ tr }) => {
      markAsClipboardEdit(tr, 'paste')
      if (dictation) markAsDictation(tr, dictation)
      tr.setSelection(TextSelection.create(tr.doc, from, to)).deleteSelection()
      return true
    })
    // Shown Markdown is read first, or each line would keep one delimiter.
    .command((props) => {
      if (lines.length > 1) collapseShownMarkdownSource(props)
      return true
    })
    .command(({ tr }) => {
      lines.forEach((line, index) => {
        if (index > 0) breakLine(tr)
        if (line === '') return
        const at = tr.selection.from
        const shown = marks.filter(
          (mark) =>
            lines.length === 1 || mark.type.name !== MARKDOWN_SOURCE_MARK,
        )
        tr.insert(at, schema.text(line, code ? [] : shown))
        tr.setSelection(TextSelection.create(tr.doc, at + line.length))
      })
      return true
    })
    .scrollIntoView()
    .run()
}
