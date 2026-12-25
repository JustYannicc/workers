import { type Editor, Extension } from '@tiptap/core'
import type { Node as ProseMirrorNode } from '@tiptap/pm/model'
import {
  type EditorState,
  Plugin,
  PluginKey,
  TextSelection,
  type Transaction,
} from '@tiptap/pm/state'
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

let numbered = 0

export interface MarkedPlace {
  /** The selection it was marked with is gone or changed: behind it. */
  range(): { from: number; to: number }
  around(): PlaceAround
  /** The caret is still where it was marked. */
  followed(): boolean
  release(): void
}

export function markPlace(
  editor: Editor,
  { from, to }: { from: number; to: number } = editor.state.selection,
): MarkedPlace {
  const { doc } = editor.state
  const all = words(doc, 0, doc.content.size)
  const taken = words(doc, from, to)
  // A select-all is mostly left over from a copy: nobody wants it replaced.
  const end = doc.content.size
  const whole = taken !== '' && taken === all
  const last = TextSelection.atEnd(doc)
  const range = whole ? { from: last.from, to: last.from } : { from, to }
  numbered += 1
  const id = numbered
  const change = (
    next: (places: Map<number, { from: number; to: number }>) => void,
  ) => {
    if (editor.isDestroyed) return
    const places = new Map(placesOf(editor.state))
    next(places)
    editor.view.dispatch(setPlaces(editor.state.tr, places))
  }
  change((places) => places.set(id, range))
  const place = () =>
    placesOf(editor.state).get(id) ?? {
      from: Math.min(end, TextSelection.atEnd(editor.state.doc).from),
      to: TextSelection.atEnd(editor.state.doc).from,
    }
  const kept = whole ? '' : taken
  return {
    range() {
      const at = place()
      const same = words(editor.state.doc, at.from, at.to) === kept
      return same ? at : { from: at.to, to: at.to }
    },
    around() {
      const { from: start, to: stop } = this.range()
      const now = editor.state.doc
      return {
        before: words(now, 0, start),
        after: words(now, stop, now.content.size),
        code: now.resolve(start).parent.type.spec.code === true,
      }
    },
    followed() {
      const { selection } = editor.state
      const at = place()
      return whole || (selection.from === at.from && selection.to === at.to)
    },
    release: () => change((places) => places.delete(id)),
  }
}

/** One spoken line, in the style of the words it goes into. */
export function insertLine(
  editor: Editor,
  text: string,
  { from, to }: { from: number; to: number },
  dictation?: Dictation,
): void {
  const tr = markAsClipboardEdit(
    editor.state.tr.insertText(text, from, to),
    'paste',
  )
  if (dictation) markAsDictation(tr, dictation)
  tr.setSelection(TextSelection.create(tr.doc, tr.mapping.map(to)))
  editor.view.dispatch(tr.scrollIntoView())
}
