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
import { dictationIn } from './place'
import {
  ALL_TYPED,
  type Change,
  type ChangedBy,
  carryOn,
  difference,
  type Owners,
} from './whose-words'

/**
 * Lights up the phrases of skills in what the person writes. Nothing in the
 * draft changes by it: the highlight is a decoration, and what goes along with
 * the message is read from here (`skillsOfDraft`).
 *
 * Only the person's own words count, typed or spoken (`whose-words.ts`). What
 * was pasted or put in by something else stays dark, also after they wrote
 * around it, and so does a draft nobody remembers how it came about.
 */

export interface LitPhrase {
  from: number
  to: number
  skills: string[]
  /** Those of them that go along with the message. */
  going: string[]
}

/** What is known about the draft beside its text. */
interface Kept extends Owners {
  /** Skills taken back in this message. */
  off: ReadonlySet<string>
  /** Offers the person took. */
  picked: ReadonlySet<string>
}

interface PhraseState extends Kept {
  text: string
  /** The choices the draft was opened with. */
  opened: Pick<Kept, 'off' | 'picked'>
  index: PhraseIndex | null
  lit: LitPhrase[]
  decorations: DecorationSet
}

const Key = new PluginKey<PhraseState>('composer-skill-phrases')
/** Stands for a chip or token: no letter, and nothing to look for. */
const ATOM = '\uFFFC'
const NOTHING: Kept = {
  ...ALL_TYPED,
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

// Nodes never change, so typing looks only at the line it changed. `asked`:
// what else the answer hangs on.
const foundIn = new WeakMap<
  ProseMirrorNode,
  { index: PhraseIndex; asked: string; matches: PhraseMatch[] }
>()

function matchesIn(
  line: Line,
  index: PhraseIndex,
  { foreign, spoken }: Owners,
  without: ReadonlySet<string>,
): PhraseMatch[] {
  const { length } = line.text
  const here = <T extends TextRange>(ranges: readonly T[]) =>
    ranges.flatMap((range) => {
      const start = Math.max(range.start - line.start, 0)
      const end = Math.min(range.end - line.start, length)
      return end > start ? [{ ...range, start, end }] : []
    })
  const inserted = here(foreign)
  const dictated = here(spoken)
  if (inserted.some(({ start, end }) => start === 0 && end === length))
    return []
  const asked = JSON.stringify([[...without].sort(), inserted, dictated])
  const known = foundIn.get(line.node)
  if (known?.index === index && known.asked === asked) return known.matches
  const matches = findPhrases(line.text, index, {
    leaveOut: [...inserted, ...codeIn(line)],
    present: without,
    dictated,
  })
  foundIn.set(line.node, { index, asked, matches })
  return matches
}

/* ── whose words they are ────────────────────────────────────────── */

/** Where dictation went, by its steps: comparing the texts would be a letter
 *  or more off when what stood there begins or ends like it. */
function dictatedAt(
  tr: Transaction,
  lines: readonly Line[],
  longer: number,
): Change {
  let from = Number.POSITIVE_INFINITY
  let to = 0
  tr.mapping.maps.forEach((map, n) => {
    const rest = tr.mapping.slice(n + 1)
    map.forEach((_from, _to, start, end) => {
      from = Math.min(from, rest.map(start, -1))
      to = Math.max(to, rest.map(end))
    })
  })
  const inText = (pos: number) => {
    const line = lines.filter((each) => each.pos <= pos).at(-1)
    return line ? line.start + Math.min(pos - line.pos, line.text.length) : 0
  }
  const start = inText(from)
  const newEnd = inText(to)
  return { start, oldEnd: Math.max(start, newEnd - longer), newEnd }
}

function changeBy(tr: Transaction, longer: number): ChangedBy {
  // Dictation counts as a paste too, for the undo.
  const dictation = dictationIn(tr)
  if (dictation) return dictation
  // Words dragged within the draft leave it as long as it was.
  const dropped = tr.getMeta('uiEvent') === 'drop' && longer > 0
  if (isPasteTransaction(tr) || dropped) return 'insert'
  if (isHistoryTransaction(tr)) return 'undo'
  return tr.getMeta('composition') == null ? 'edit' : 'ime'
}

function ownersAfter(
  tr: Transaction,
  old: PhraseState,
  lines: readonly Line[],
  text: string,
): PhraseState {
  const spoken = dictationIn(tr) !== undefined
  if (text === old.text && !spoken) return old
  const longer = text.length - old.text.length
  const change = spoken
    ? dictatedAt(tr, lines, longer)
    : difference(old.text, text)
  return {
    ...old,
    ...carryOn(old, old.text, text, change, changeBy(tr, longer)),
  }
}

/* ── commands ────────────────────────────────────────────────────── */

/** By editor, which each has a schema of its own: a draft that is opened starts
 *  the plugin anew, and it knows nothing else then. */
const noMessage = new WeakMap<Schema, (text: string) => boolean>()

/** What says that a draft is a command whose words go to no agent. Nothing
 *  lights up in one: no skill could go along. */
export function tellCommands(
  view: EditorView,
  isNoMessage: (text: string) => boolean,
): void {
  noMessage.set(view.state.schema, isNoMessage)
  tell(view, null)
}

/* ── drafts that come back ───────────────────────────────────────── */

/** Drafts left a moment ago (another chat, a message that was sent and
 *  refused), by chat and words. For this page only: nothing of it is stored. */
const remembered = new Map<string, Kept>()
const REMEMBERED = 20

/** The blanks around a draft go when it is sent. */
const keyOf = (chat: string, text: string) => `${chat}\n${text.trim()}`
const leadOf = (text: string) => text.length - text.trimStart().length
const moved = <T extends Kept>(kept: T, by: number): T => {
  const all = <R extends TextRange>(ranges: readonly R[]) =>
    ranges.map((range) => ({
      ...range,
      start: range.start + by,
      end: range.end + by,
    }))
  return { ...kept, foreign: all(kept.foreign), spoken: all(kept.spoken) }
}

/** Before the editor lets go of a draft. */
export function rememberDraft(
  chat: string | undefined,
  state: EditorState,
): void {
  const known = Key.getState(state)
  if (chat === undefined || !known?.text.trim()) return
  const { text, foreign, inserted, spoken, said, off, picked } = known
  const key = keyOf(chat, text)
  remembered.delete(key)
  const kept = { foreign, inserted, spoken, said, off, picked }
  remembered.set(key, moved(kept, -leadOf(text)))
  for (const oldest of remembered.keys()) {
    if (remembered.size <= REMEMBERED) break
    remembered.delete(oldest)
  }
}

/** What stood in a chat's box when it went from the page: while a question has
 *  its place, that draft can grow. */
const left = new Map<string, string>()

/** Before the box itself goes. */
export function leaveDraft(chat: string | undefined, state: EditorState): void {
  rememberDraft(chat, state)
  if (chat !== undefined)
    left.set(chat, (Key.getState(state)?.text ?? '').trim())
}

/** The draft of the box that went, with something added behind it, such as the
 *  words of an answer: what was there is known as before, the rest stays dark. */
function knownStart(chat: string, text: string): Kept | undefined {
  const start = left.get(chat)
  const whole = text.trim()
  if (!start || !whole.startsWith(start)) return undefined
  if (!/^\s/.test(whole.slice(start.length))) return undefined
  const kept = remembered.get(keyOf(chat, start))
  if (!kept) return undefined
  const added = { start: start.length, end: whole.length }
  return { ...kept, foreign: [...kept.foreign, added] }
}

/** Once a draft is open: what the page still knows of it. Without anything it
 *  stays dark. */
export function recallDraft(chat: string | undefined, view: EditorView): void {
  if (chat === undefined) return
  const text = Key.getState(view.state)?.text ?? ''
  const kept = remembered.get(keyOf(chat, text)) ?? knownStart(chat, text)
  if (!kept) return
  tell(view, moved(kept, leadOf(text)))
}

/** The draft just opened is a message of the person's that waits, and went
 *  with `skills`. All of its words are theirs, and the choice they made holds. */
export function openAsOwn(view: EditorView, skills: readonly string[]): void {
  const picked = new Set(skills)
  let kept: Kept = { ...NOTHING, picked }
  const going = () => litPhrases(view.state).flatMap((phrase) => phrase.going)
  tell(view, kept)
  const found = new Set(going())
  const text = Key.getState(view.state)?.text ?? ''
  if (skills.some((id) => !found.has(id))) {
    // It was dictated: "baby sit" had taken a skill along.
    const all = { start: 0, end: text.length, heard: text }
    kept = { ...kept, spoken: [all] }
    tell(view, kept)
  }
  const off = new Set(going().filter((id) => !picked.has(id)))
  if (off.size > 0) tell(view, { ...kept, off })
}

function tell(view: EditorView, kept: Kept | null): void {
  view.dispatch(
    view.state.tr.setMeta(Key, { kept }).setMeta('addToHistory', false),
  )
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

/** Escape in words that take a skill along takes them back. True: nothing else
 *  gets the key. An offer nobody took is nothing to take back. */
export function takeBackAtCaret(view: EditorView): boolean {
  const phrase = atCaret(view.state)
  if (!phrase || phrase.going.length === 0) return false
  takeBack(view, phrase)
  return true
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
  const { index, off, picked, text } = state
  if (!index || noMessage.get(doc.type.schema)?.(text))
    return { ...state, lit: [], decorations: DecorationSet.empty }
  const without = new Set([...skillsNamed(doc), ...off])
  const lit = lines.flatMap((line) =>
    line.silent
      ? []
      : matchesIn(line, index, state, without).map(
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
            return lightUp(doc, lines, {
              ...NOTHING,
              // Nobody saw how it was written.
              foreign: text ? [{ start: 0, end: text.length }] : [],
              inserted: [text],
              opened: NOTHING,
              text,
              index: skillPhrases().index,
            })
          },
          apply: (tr, old, _, { doc }) => {
            const told = tr.getMeta(Key) as { kept: Kept | null } | undefined
            if (!tr.docChanged && !told) return old
            const { lines, text } = linesOf(doc)
            const kept = ownersAfter(tr, old, lines, text)
            return lightUp(doc, lines, {
              ...(told?.kept ?? withChoices(kept, tr)),
              opened: told?.kept ?? old.opened,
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
          return { destroy: onSkillPhrases(() => tell(view, null)) }
        },
      }),
    ]
  },
})

const NO_PHRASES: LitPhrase[] = []
export function litPhrases(state: EditorState): LitPhrase[] {
  return Key.getState(state)?.lit ?? NO_PHRASES
}

const same = (a: ReadonlySet<string>, b: ReadonlySet<string>) =>
  a.size === b.size && [...a].every((id) => b.has(id))

/** Whether the person took a skill back, or picked one, since it was opened. */
export function choicesChanged(state: EditorState): boolean {
  const known = Key.getState(state)
  if (!known) return false
  const { off, picked, opened } = known
  return !same(off, opened.off) || !same(picked, opened.picked)
}

const NO_SKILLS: ReadonlySet<string> = new Set()
export function skillsTakenBack(state: EditorState): ReadonlySet<string> {
  return Key.getState(state)?.off ?? NO_SKILLS
}

/**
 * The skills that go along with the draft as it stands, each once. Only of
 * words that are lit on the page: while an IME still writes a word, ProseMirror
 * draws nothing in it.
 */
export function skillsOfDraft({ state, dom }: EditorView): string[] {
  const drawn = litPhrases(state).filter(({ from }) =>
    dom.querySelector(`[data-skill-phrase="${from}"]`),
  )
  return [...new Set(drawn.flatMap((phrase) => phrase.going))]
}
