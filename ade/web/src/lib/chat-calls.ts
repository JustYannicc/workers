import { useEffect } from 'react'
import { usePart } from '@/hooks/use-part-choices'
import { plainWords } from '@/lib/chat-parts'
import { registerPageCommands } from '@/lib/page-commands'
import { readPartChoice } from '@/lib/part-entries'
import { partCommands } from '@/lib/parts/part-commands'
import { createPartKind, type PartOffer } from '@/lib/parts/part-kind'
import { plainFields } from '@/lib/parts/plain-fields'
import type { ChatCalls, LookOffer, PageCommand } from '@/types/injectable-ui'

/**
 * How what an agent called is drawn: a description the ADE reads into values
 * of its own and draws itself. A look never gets what a call says. The words
 * with the reason of a failure, and how the call stands, are always on the
 * line; which calls show at all is not a look's to say, and one that waits for
 * the person is drawn as the ADE draws it, whatever was chosen.
 */
export type CallsLook = Required<ChatCalls>
export type CallPiece = CallsLook['line'][number]

export interface OfferedCalls extends CallsLook, PartOffer {}

const PIECES = ['time', 'symbol', 'words', 'count', 'took', 'state'] as const
const ALWAYS = ['words', 'state'] as const
const LETTERS = ['text', 'mono'] as const
const HEIGHTS = ['low', 'normal', 'high'] as const
const FAILED = ['mark', 'color'] as const
const FIELDS = ['id', 'title', 'description', 'look']
const LOOK_FIELDS = ['line', 'letters', 'height', 'failed']
const CALL = 'looks.offer'

/** The calls as they were. */
export const OWN_CALLS: OfferedCalls = {
  key: 'ade:lines',
  title: "The ADE's own",
  description: 'Quiet lines: what happened, then how long it took.',
  line: ['symbol', 'words', 'count', 'took', 'state'],
  letters: 'text',
  height: 'normal',
  failed: 'mark',
}

const LOG: OfferedCalls = {
  key: 'ade:log',
  title: 'Log',
  description: 'Close lines with the time in front, failures in color.',
  line: ['time', 'state', 'words', 'count', 'took'],
  letters: 'mono',
  height: 'low',
  failed: 'color',
}

function oneOf<T extends string>(
  value: unknown,
  names: readonly T[],
  field: string,
): T {
  const found = names.find((name) => name === value)
  if (found === undefined)
    throw new Error(`${CALL}: ${field} is one of ${names.join(', ')}`)
  return found
}

/** What stands in a worker's list, as it stands: nothing of its own runs, and
 *  the list that goes on is ours. */
function readLine(value: unknown): readonly CallPiece[] {
  if (value === undefined) return OWN_CALLS.line
  if (!Array.isArray(value))
    throw new Error(`${CALL}: line is a list of ${PIECES.join(', ')}`)
  const length = Number(Object.getOwnPropertyDescriptor(value, 'length')?.value)
  if (!(length <= PIECES.length))
    throw new Error(`${CALL}: line names each piece once`)
  const line: CallPiece[] = []
  for (let at = 0; at < length; at++)
    line.push(
      oneOf(Object.getOwnPropertyDescriptor(value, at)?.value, PIECES, 'line'),
    )
  if (new Set(line).size !== line.length)
    throw new Error(`${CALL}: line names each piece once`)
  for (const piece of ALWAYS)
    if (!line.includes(piece))
      throw new Error(`${CALL}: line always has ${ALWAYS.join(' and ')}`)
  return line
}

/** What a worker offers, checked: throws at the call that got it wrong. */
export function readCallsLook(
  offer: LookOffer<'chat-calls'>,
  scope: string,
  path: string,
): OfferedCalls {
  const raw = plainFields(offer, FIELDS, CALL)
  if (typeof raw.id !== 'string' || !/^[a-z][a-z0-9-]*$/.test(raw.id))
    throw new Error(`${CALL}: a kebab-case id is required`)
  const title = typeof raw.title === 'string' ? plainWords(raw.title, 60) : ''
  if (title === '') throw new Error(`${CALL}: a title is required`)
  const key = `${scope}/${raw.id}`
  if (readPartChoice(key) === null)
    throw new Error(`${CALL}: ${key} can't be kept as a choice`)
  const said = plainFields(raw.look, LOOK_FIELDS, `${CALL}: look`)
  const look: CallsLook = {
    line: readLine(said.line),
    letters: oneOf(said.letters ?? 'text', LETTERS, 'letters'),
    height: oneOf(said.height ?? 'normal', HEIGHTS, 'height'),
    failed: oneOf(said.failed ?? 'mark', FAILED, 'failed'),
  }
  return {
    key,
    title,
    description:
      typeof raw.description === 'string'
        ? plainWords(raw.description, 120)
        : undefined,
    path,
    // It has no code: what it says is all there is to it.
    revision: `${look.line.join(' ')}, ${look.letters} ${look.height} ${look.failed}`,
    ...look,
  }
}

export const chatCalls = createPartKind<OfferedCalls>({
  entry: 'console-chat-calls',
  standard: OWN_CALLS.key,
})
for (const look of [OWN_CALLS, LOG]) chatCalls.offer(look)

/** The chosen look; null for the ADE's own, also while another isn't there.
 *  Each group of calls in a chat asks for it and hands it to its lines. */
export function useCallsLook(): OfferedCalls | null {
  const { offers, wanted } = usePart(chatCalls)
  if (wanted === OWN_CALLS.key) return null
  return offers.find((look) => look.key === wanted) ?? null
}

export const chatCallsCommands = (
  offers?: readonly PartOffer[],
): PageCommand[] =>
  partCommands(
    chatCalls,
    {
      id: 'chat-calls',
      label: 'Calls',
      detail: 'How what an agent called is drawn',
      keywords: ['functions', 'tools', 'log', 'rows', 'look'],
    },
    offers,
  )

/** The palette's rows, there whatever is on screen. Mounted by `App`. */
export function useChatCallsCommands(): void {
  const { offers } = usePart(chatCalls)
  useEffect(
    () =>
      registerPageCommands({
        pageId: 'chat-calls',
        pageTitle: 'Chat',
        source: 'worker',
        commands: chatCallsCommands(offers),
      }),
    [offers],
  )
}
