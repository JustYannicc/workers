import type { AssistantMessage, Message } from '@/types/chat'

/*
 * Taken over from T3 Code (packages/shared/src/turnFoldReplies.ts and
 * orchestrationV2Timeline.ts), Copyright (c) 2026 T3 Tools Inc., MIT: see
 * ade/NOTICE. What a reply looks like is judged as there; the calls are iii's.
 */

const STRUCTURE = /(?:^#{1,6}\s+\S|^```|^\|.+\|\s*$)/m
const LIST_ITEM = /^\s*(?:[-*+]|\d+\.)\s+\S/gm

const PROGRESS_NOTE =
  /^(?:now )?(?:let me|i(?:['’]ll| will| am|['’]m) (?:now |going to )?(?:check|read|look|inspect|run|search|edit|update|fix|test|verify|start|open|create|write|build|investigate|fetch|pull|push|commit|wait|watch|review|compare|trace|find|grep|scan|query|continue|proceed|try|clean|kill|stop)|i(?:['’]m| am) (?:now |still |currently )?(?:checking|reading|looking|inspecting|running|searching|editing|updating|fixing|testing|verifying|starting|opening|creating|writing|building|investigating|fetching|pulling|pushing|committing|waiting|watching|reviewing|comparing|tracing|finding|grepping|scanning|querying|continuing|proceeding|trying|cleaning|killing|stopping))\b/i
/** "Let me" also opens answers: "Let me be clear: …". */
const ANSWER_OPENER =
  /^(?:now )?let me\s+(?:just |briefly )?(?:take a (?:moment|second) to )?(?:know|be (?:clear|honest|direct|upfront|explicit)|summari[sz]e|explain|clarify|recap|answer|restate|reiterate)\b/i

/** What an agent calls to wait or tidy up once it has answered. */
const TIDYING = new Set([
  'agent::plan',
  'engine::observers::dispose',
  'github::pr::unwatch',
  'github::pr::watch',
  'harness::observe',
  'harness::observers::dispose',
  'harness::unobserve',
])

const MAX_TIDYING = 4
/** A long answer stays across one real call too, such as a note it edits. */
const MAX_WORK = 1
const MIN_ANSWER = 180
const LONG_ANSWER = 400

const listItems = (text: string) => text.match(LIST_ITEM)?.length ?? 0

/** A short closing line without headings, code, tables or a list. */
const isSignOff = (text: string) =>
  text.length <= 260 && !STRUCTURE.test(text) && listItems(text) < 2

/** "Let me check the tests": a step's words, not an answer. English only. */
const isProgressNote = (text: string) =>
  text.length < 320 &&
  !text.includes('\n\n') &&
  !STRUCTURE.test(text) &&
  listItems(text) === 0 &&
  PROGRESS_NOTE.test(text) &&
  !ANSWER_OPENER.test(text)

/**
 * The answer a turn's last reply only signs off: "Watching #123." after a
 * long reply and the call that watches it. Null when the last reply is the
 * answer itself, or too much work or a question stands between the two.
 */
export function answerBefore(
  turn: readonly Message[],
  last: AssistantMessage,
  questionIds: ReadonlySet<string>,
): AssistantMessage | null {
  const closing = last.content.trim()
  if (last.pictures?.length || !isSignOff(closing)) return null
  let tidying = 0
  let work = 0
  for (let index = turn.indexOf(last) - 1; index >= 0; index--) {
    const message = turn[index]
    if (message.role === 'function-call') {
      if (questionIds.has(message.functionId)) return null
      if (TIDYING.has(message.functionId)) tidying++
      else work++
      if (tidying > MAX_TIDYING || work > MAX_WORK) return null
    }
    if (message.role !== 'assistant') continue
    const text = message.content.trim()
    if (text.length < MIN_ANSWER) continue
    const isAnswer =
      text.length >= (work > 0 ? LONG_ANSWER : closing.length * 1.5) &&
      !isProgressNote(text)
    return isAnswer ? message : null
  }
  return null
}
