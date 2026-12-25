import { Extension } from '@tiptap/core'
import { isHistoryTransaction } from '@tiptap/pm/history'
import type { Node as ProseMirrorNode, Schema } from '@tiptap/pm/model'
import {
  type EditorState,
  Plugin,
  PluginKey,
  type Transaction,
} from '@tiptap/pm/state'
import { Step, StepMap, StepResult } from '@tiptap/pm/transform'
import { Decoration, DecorationSet, type EditorView } from '@tiptap/pm/view'
import { COMPOSER_TOKEN_NODE } from '@/lib/composer-editor/tokens'
import { isPasteTransaction } from '@/lib/composer-editor/undo-grouping'
import type { TextRange } from '@/lib/phrase-words'
import {
  onSkillPhrases,
  refreshSkillPhrases,
  skillPhrases,
} from '@/lib/skill-phrase-source'
import {
  findPhrases,
  type PhraseIndex,
  type PhraseMatch,
} from '@/lib/skill-phrases'
import { SKILL_PREFIX } from '@/lib/slash-commands'

/**
 * Lights up the phrases of skills in what the person writes. Nothing in the
 * draft changes by it: the highlight is a decoration, and what goes along with
 * the message is read from here (`skillsOfDraft`).
 *
 * Only the person's own words count. What was pasted or put in by something
 * else stays dark, also after they wrote around it, and so does a draft nobody
 * remembers how it came about.
 */

export interface LitPhrase {
  from: number
  to: number
  skills: string[]
  /** Those of them that go along with the message. */
  going: string[]
}

/** What is known about the draft beside its text. */
interface Kept {
  /** Not the person's words, by place in `text`. */
  foreign: TextRange[]
  /** What was put in, to know it again when an undo brings it back. */
  inserted: readonly string[]
  /** Skills taken back in this message. */
  off: ReadonlySet<string>
  /** Offers the person took. */
  picked: ReadonlySet<string>
}

interface PhraseState extends Kept {
  /** The same as long as the draft is. */
  draft: object
  text: string
  index: PhraseIndex | null
  lit: LitPhrase[]
  decorations: DecorationSet
}

const Key = new PluginKey<PhraseState>('composer-skill-phrases')
/** Stands for a chip or token: no letter, and nothing to look for. */
const ATOM = '\uFFFC'
const NOTHING: Kept = {
  foreign: [],
  inserted: [],
  off: new Set(),
  picked: new Set(),
}

/* ── the draft's words ───────────────────────────────────────────── */

interface Line {
  node: ProseMirrorNode
  /** Where its content begins in the document. */
  pos: number
  /** Where it begins in the draft's text. */
  start: number
  text: string
  /** Code, or a quoted line. */
  silent: boolean
}

function linesOf(doc: ProseMirrorNode): { lines: Line[]; text: string } {
  const lines: Line[] = []
  let start = 0
  const walk = (parent: ProseMirrorNode, at: number, silent: boolean) => {
    parent.forEach((node, offset) => {
      const pos = at + offset + 1
      const quiet =
        silent ||
        node.type.name === 'blockquote' ||
        Boolean(node.type.spec.code)
      if (!node.isTextblock) {
        walk(node, pos, quiet)
        return
      }
      const text = node.textBetween(0, node.content.size, undefined, (leaf) =>
        leaf.type.name === 'hardBreak' ? '\n' : ATOM,
      )
      lines.push({ node, pos, start, text, silent: quiet })
      start += text.length + 1
    })
  }
  walk(doc, 0, false)
  return { lines, text: lines.map((line) => line.text).join('\n') }
}

/** The skills the draft has as `/skill:…` already. */
function skillsNamed(doc: ProseMirrorNode): Set<string> {
  const named = new Set<string>()
  doc.descendants((node) => {
    if (node.type.name !== COMPOSER_TOKEN_NODE) return
    const source = String(node.attrs.source)
    if (source.startsWith(SKILL_PREFIX)) {
      named.add(source.slice(SKILL_PREFIX.length))
    }
  })
  return named
}

function codeIn({ node }: Line): TextRange[] {
  const ranges: TextRange[] = []
  node.forEach((child, start) => {
    if (child.marks.some((mark) => mark.type.spec.code)) {
      ranges.push({ start, end: start + child.nodeSize })
    }
  })
  return ranges
}

// Nodes never change, so typing looks only at the line it changed.
const foundIn = new WeakMap<
  ProseMirrorNode,
  { index: PhraseIndex; without: string; matches: PhraseMatch[] }
>()

function matchesIn(
  line: Line,
  index: PhraseIndex,
  foreign: readonly TextRange[],
  without: ReadonlySet<string>,
): PhraseMatch[] {
  const end = line.start + line.text.length
  const inserted = foreign.flatMap((range) =>
    range.start < end && range.end > line.start
      ? [{ start: range.start - line.start, end: range.end - line.start }]
      : [],
  )
  const names = [...without].sort().join('\n')
  const known = inserted.length === 0 ? foundIn.get(line.node) : undefined
  if (known?.index === index && known.without === names) return known.matches
  const matches = findPhrases(line.text, index, {
    leaveOut: [...inserted, ...codeIn(line)],
    present: without,
  })
  if (inserted.length === 0) {
    foundIn.set(line.node, { index, without: names, matches })
  }
  return matches
}

/* ── whose words they are ────────────────────────────────────────── */

/** The one place where two texts differ, in each of them. */
function difference(before: string, after: string) {
  const most = Math.min(before.length, after.length)
  let start = 0
  while (start < most && before[start] === after[start]) start += 1
  let same = 0
  while (
    same < most - start &&
    before[before.length - 1 - same] === after[after.length - 1 - same]
  ) {
    same += 1
  }
  return {
    start,
    oldEnd: before.length - same,
    newEnd: after.length - same,
  }
}

/** Shorter pieces an undo brings back could be anybody's. */
const TELLING = 3

function carryOn(old: PhraseState, text: string, tr: Transaction): Kept {
  const { start, oldEnd, newEnd } = difference(old.text, text)
  const shift = newEnd - oldEnd
  const foreign = old.foreign.flatMap((range): TextRange[] => [
    { start: range.start, end: Math.min(range.end, start) },
    {
      start: Math.max(range.start, oldEnd) + shift,
      end: range.end + shift,
    },
  ])
  const added = text.slice(start, newEnd)
  const isInsert = isPasteTransaction(tr) || tr.getMeta('uiEvent') === 'drop'
  let inserted = old.inserted
  let isForeign = isInsert
  if (isInsert && added.trim()) inserted = [...inserted, added]
  if (!isInsert && isHistoryTransaction(tr)) {
    const piece = added.trim()
    isForeign =
      piece.length >= TELLING &&
      inserted.some((one) => one.includes(piece) || piece.includes(one.trim()))
  } else if (!isInsert && added.length > 1) {
    // Not typed letter by letter. An IME writes whole words, everything else
    // only moves what was there, so it stays what it was.
    const touched = old.foreign.some(
      (range) => range.start < oldEnd && range.end > start,
    )
    isForeign = touched && tr.getMeta('composition') == null
  }
  if (isForeign) foreign.push({ start, end: newEnd })
  return {
    ...old,
    foreign: foreign.filter((range) => range.end > range.start),
    inserted,
  }
}

/** Drafts left a moment ago (another chat, a message that came back), by
 *  their text. For this page only: nothing of it is stored. */
const remembered = new Map<string, Kept>()
const REMEMBERED = 20

function remember({ text, foreign, inserted, off, picked }: PhraseState) {
  if (!text.trim()) return
  remembered.delete(text)
  remembered.set(text, { foreign, inserted, off, picked })
  for (const oldest of remembered.keys()) {
    if (remembered.size <= REMEMBERED) break
    remembered.delete(oldest)
  }
}

/* ── what the person says to a phrase ────────────────────────────── */

type Choice = 'off' | 'picked'

/**
 * "Not this time", or taking an offer. It changes nothing in the document, but
 * as a step it is in the history, so an undo takes it back.
 */
class SkillChoiceStep extends Step {
  readonly skills: readonly string[]
  readonly choice: Choice
  readonly on: boolean

  constructor(skills: readonly string[], choice: Choice, on: boolean) {
    super()
    this.skills = skills
    this.choice = choice
    this.on = on
  }

  apply(doc: ProseMirrorNode) {
    return StepResult.ok(doc)
  }

  getMap() {
    return StepMap.empty
  }

  invert() {
    return new SkillChoiceStep(this.skills, this.choice, !this.on)
  }

  map() {
    return this
  }

  toJSON() {
    const { skills, choice, on } = this
    return { stepType: 'composerSkillChoice', skills, choice, on }
  }

  static fromJSON(_schema: Schema, json: SkillChoiceStep) {
    return new SkillChoiceStep(json.skills, json.choice, json.on)
  }
}
Step.jsonID('composerSkillChoice', SkillChoiceStep)

function withChoices(kept: Kept, tr: Transaction): Kept {
  let next = kept
  for (const step of tr.steps) {
    if (!(step instanceof SkillChoiceStep)) continue
    const changed = new Set(next[step.choice])
    for (const id of step.skills) {
      if (step.on) changed.add(id)
      else changed.delete(id)
    }
    next = { ...next, [step.choice]: changed }
  }
  return next
}

/** "Not this time": none of the phrase's skills goes along with this message. */
export function takeBack(view: EditorView, { skills }: LitPhrase): void {
  view.dispatch(view.state.tr.step(new SkillChoiceStep(skills, 'off', true)))
}

/** Takes an offer, or one of several skills with the same phrase. */
export function pickSkill(
  view: EditorView,
  { going }: LitPhrase,
  id: string,
): void {
  const tr = view.state.tr.step(new SkillChoiceStep([id], 'picked', true))
  const others = going.filter((other) => other !== id)
  if (others.length > 0) tr.step(new SkillChoiceStep(others, 'picked', false))
  view.dispatch(tr)
}

/** The lit words the caret is in, or right behind. */
function atCaret(state: EditorState): LitPhrase | undefined {
  const { empty, from } = state.selection
  if (!empty) return undefined
  return Key.getState(state)?.lit.find(
    (phrase) => phrase.from <= from && from <= phrase.to,
  )
}

/** Escape in lit words takes them back. True: nothing else gets the key. */
export function takeBackAtCaret(view: EditorView): boolean {
  const phrase = atCaret(view.state)
  if (phrase) takeBack(view, phrase)
  return phrase !== undefined
}

/** Tab in an offer takes it, and of several skills the next at each press.
 *  After the last, and in words that are sure, Tab is what it always is. */
export function pickAtCaret(view: EditorView): boolean {
  const phrase = atCaret(view.state)
  if (!phrase) return false
  const { skills, going } = phrase
  const next = skills[going.length > 0 ? skills.indexOf(going[0]) + 1 : 0]
  if (!next) return false
  pickSkill(view, phrase, next)
  return true
}

/* ── the plugin ──────────────────────────────────────────────────── */

function lightUp(
  doc: ProseMirrorNode,
  lines: readonly Line[],
  state: Omit<PhraseState, 'lit' | 'decorations'>,
): PhraseState {
  const { index, foreign, off, picked } = state
  if (!index) return { ...state, lit: [], decorations: DecorationSet.empty }
  const without = new Set([...skillsNamed(doc), ...off])
  const lit = lines.flatMap((line) =>
    line.silent
      ? []
      : matchesIn(line, index, foreign, without).map(
          ({ start, end, skills, sure }): LitPhrase => ({
            from: line.pos + start,
            to: line.pos + end,
            skills,
            going: sure ? skills : skills.filter((id) => picked.has(id)),
          }),
        ),
  )
  const decorations = DecorationSet.create(
    doc,
    lit.map(({ from, to, going }) =>
      Decoration.inline(from, to, {
        class: going.length > 0 ? 'composer-phrase' : 'composer-phrase-offer',
        'data-skill-phrase': String(from),
      }),
    ),
  )
  return { ...state, lit, decorations }
}

export const ComposerSkillPhrases = Extension.create({
  name: 'composer-skill-phrases',
  addProseMirrorPlugins() {
    return [
      new Plugin<PhraseState>({
        key: Key,
        state: {
          init: (_, { doc }) => {
            const { lines, text } = linesOf(doc)
            const unknown = {
              ...NOTHING,
              foreign: [{ start: 0, end: text.length }],
            }
            return lightUp(doc, lines, {
              ...(text ? (remembered.get(text) ?? unknown) : NOTHING),
              draft: {},
              text,
              index: skillPhrases().index,
            })
          },
          apply: (tr, old, _, { doc }) => {
            const said = tr.getMeta(Key) as 'own' | 'phrases' | undefined
            if (!tr.docChanged && said === undefined) return old
            const { lines, text } = linesOf(doc)
            const kept = text === old.text ? old : carryOn(old, text, tr)
            return lightUp(doc, lines, {
              ...withChoices(kept, tr),
              ...(said === 'own' ? { foreign: [] } : {}),
              draft: old.draft,
              text,
              index: skillPhrases().index,
            })
          },
        },
        props: {
          decorations: (state) => Key.getState(state)?.decorations,
          handleDOMEvents: {
            focus: () => {
              void refreshSkillPhrases()
              return false
            },
          },
        },
        view: (view) => {
          void refreshSkillPhrases()
          const stop = onSkillPhrases(() =>
            view.dispatch(
              view.state.tr
                .setMeta(Key, 'phrases')
                .setMeta('addToHistory', false),
            ),
          )
          return {
            update: ({ state }, previous) => {
              const before = Key.getState(previous)
              if (before && before.draft !== Key.getState(state)?.draft) {
                remember(before)
              }
            },
            destroy: () => {
              stop()
              const last = Key.getState(view.state)
              if (last) remember(last)
            },
          }
        },
      }),
    ]
  },
})

/** The draft just opened is the person's own, though nobody saw it typed: a
 *  message of theirs that waits in the queue. */
export function markDraftAsOwn(view: EditorView): void {
  view.dispatch(
    view.state.tr.setMeta(Key, 'own').setMeta('addToHistory', false),
  )
}

const NO_PHRASES: LitPhrase[] = []
export function litPhrases(state: EditorState): LitPhrase[] {
  return Key.getState(state)?.lit ?? NO_PHRASES
}

/** The skills that go along with the draft as it stands, each once. */
export function skillsOfDraft(state: EditorState): string[] {
  return [...new Set(litPhrases(state).flatMap((phrase) => phrase.going))]
}
