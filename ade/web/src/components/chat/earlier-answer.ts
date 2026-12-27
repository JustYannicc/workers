import type { AssistantMessage, Message } from '@/types/chat'

/*
 * What a reply looks like is judged as in T3 Code (packages/shared/src/
 * turnFoldReplies.ts and orchestrationV2Timeline.ts), Copyright (c) 2026 T3
 * Tools Inc., MIT: see ade/NOTICE. When it stays, and the calls, are iii's.
 */

const TABLE_OR_CODE = /^\s*```|^\s*\|.+\|\s*$/m
const LIST_OR_HEADING = /^\s*(?:[-*+]|\d+\.|#{1,6})\s+\S/m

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

/** An answer wherever it stands in the turn. */
const LONG_ANSWER = 400
/** An answer when at most one call that does something comes after it. */
const MIN_ANSWER = 180

/** "Let me check the tests": a step's words, not an answer. English only. */
const isProgressNote = (text: string) =>
  !text.includes('\n\n') &&
  !LIST_OR_HEADING.test(text) &&
  PROGRESS_NOTE.test(text) &&
  !ANSWER_OPENER.test(text)

/**
 * The answer an agent gave before its closing words: "Saved and pushed." after
 * the long reply it saved. The last reply above `end` that is one, whatever the
 * closing words look like.
 */
export function earlierAnswer(
  turn: readonly Message[],
  end: number,
): AssistantMessage | null {
  let calls = 0
  for (let index = end - 1; index >= 0; index--) {
    const message = turn[index]
    if (message.role === 'function-call' && !TIDYING.has(message.functionId)) {
      calls++
    }
    if (message.role !== 'assistant') continue
    const text = message.content.trim()
    if (TABLE_OR_CODE.test(text)) return message
    const least = calls > 1 ? LONG_ANSWER : MIN_ANSWER
    if (text.length >= least && !isProgressNote(text)) return message
  }
  return null
}
