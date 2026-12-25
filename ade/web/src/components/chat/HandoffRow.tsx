/*
 * From T3 Code (`HandoffRow` and `HandoffEndpoint` in
 * `apps/web/src/components/chat/V2LifecycleRow.tsx`). Changed here: the
 * harness's own logo and name stand before the model, as text and not in a
 * tooltip, since the whole line is one button; the line says how the handover
 * stands; and a pending one says what its message will do, and can be taken
 * back there.
 * Copyright (c) 2026 T3 Tools Inc. MIT License, see `ade/NOTICE`.
 */
import { ArrowLeftRight, ArrowRight } from '@iii-workers/icons'
import { useContext } from 'react'
import { Button } from '@/components/shadcn/button'
import {
  BUILT_IN_CATALOG,
  DEFAULT_HARNESS_ID,
  type HarnessCatalog,
  type HarnessEntry,
  harnessEntry,
} from '@/lib/harnesses'
import type {
  Handover,
  HandoverAgent,
  HandoverState,
  LeftBehind,
} from '@/lib/sessions/handover'
import { counted, HandoffDetails, leftBehindWords } from './HandoffDetails'
import { HarnessMark } from './HarnessMark'
import { modelNameOfId } from './model-picker-presentation'
import { ReplyHarnessContext } from './reply-harness'
import { TimelineSystemDivider } from './TimelineSystemDivider'

const LABEL: Record<HandoverState, string> = {
  handing_over: 'Handing over',
  done: 'Handed over',
  failed: 'Handover failed',
}

/** The harness under the name it had at the time of the move. */
function harnessThen(
  catalog: HarnessCatalog,
  id: string,
  agent: HandoverAgent,
): HarnessEntry {
  const entry = harnessEntry(catalog, id)
  return agent.name ? { ...entry, name: agent.name } : entry
}

/** One move of the chat to another harness: from whom to whom, and whether
 * the new agent has read the earlier messages. */
export function HandoffRow({
  from,
  to,
  handover,
  sentence,
  sessionId,
}: {
  from: string
  to: string
  handover: Handover
  /** The harness's own sentence about the move. */
  sentence: string
  /** The chat the line stands in; without it the text can't be read. */
  sessionId?: string
}) {
  const catalog = useContext(ReplyHarnessContext)?.catalog ?? BUILT_IN_CATALOG
  const source = harnessThen(catalog, from, handover.oldAgent)
  const target = harnessThen(catalog, to, handover.newAgent)
  const failed = handover.state === 'failed'
  return (
    <div data-handover={handover.state}>
      <TimelineSystemDivider
        label={LABEL[handover.state]}
        icon={ArrowLeftRight}
        tone={failed ? 'danger' : 'neutral'}
        detail={
          <HandoffEndpoints
            source={source}
            target={target}
            oldAgent={handover.oldAgent}
            newAgent={handover.newAgent}
          />
        }
        note={
          failed
            ? failureNote(handover, source, target, (id) =>
                id === source.id
                  ? source.name
                  : id === target.id
                    ? target.name
                    : harnessEntry(catalog, id).name,
              )
            : undefined
        }
      >
        <HandoffDetails
          handover={handover}
          source={source.name}
          target={target.name}
          sentence={sentence}
          sessionId={sessionId}
        />
      </TimelineSystemDivider>
    </div>
  )
}

function HandoffEndpoints({
  source,
  target,
  oldAgent,
  newAgent,
}: {
  source: HarnessEntry
  target: HarnessEntry
  oldAgent: HandoverAgent
  newAgent: HandoverAgent
}) {
  return (
    <span className="inline-flex min-w-0 flex-wrap items-center gap-x-1.5">
      <span className="sr-only"> from </span>
      <HandoffEndpoint harness={source} agent={oldAgent} />
      <span className="inline-flex min-w-0 items-start gap-1.5">
        <span className="flex h-lh shrink-0 items-center">
          <ArrowRight aria-hidden className="size-4 shrink-0" />
        </span>
        <span className="sr-only"> to </span>
        <HandoffEndpoint harness={target} agent={newAgent} />
      </span>
    </span>
  )
}

export interface PendingHandoffRowProps {
  /** The agent that has the chat, and the one picked for the next message. */
  source: HarnessEntry
  target: HarnessEntry
  oldAgent: HandoverAgent
  newAgent: HandoverAgent
  /** Who serves the picked model, when that says more than the agent's name. */
  company?: string
  /** How many messages go along; absent when it is not known. */
  messages?: number
  /** What the page knows that was chosen for a chat of iii's and stays there. */
  leftBehind?: Exclude<LeftBehind, 'hooks'>[]
  /** Takes the pick back; absent while that can't be done. */
  onStay?: () => void
}

/** A handover that counts with the next message, at the end of the chat. */
export function PendingHandoffRow({
  source,
  target,
  oldAgent,
  newAgent,
  company,
  messages,
  leftBehind = [],
  onStay,
}: PendingHandoffRowProps) {
  const who = company ? `${target.name} (${company})` : target.name
  const part = messages ? counted(messages, 'message') : 'the messages'
  return (
    <div data-handover="pending">
      <TimelineSystemDivider
        label="Handover pending"
        icon={ArrowLeftRight}
        detail={
          <HandoffEndpoints
            source={source}
            target={target}
            oldAgent={oldAgent}
            newAgent={newAgent}
          />
        }
        note={`${who} gets ${part} of this chat with your next message. ${staysBehind(source, leftBehind, oldAgent.profile)}`}
        action={
          <Button
            variant="secondary"
            size="sm"
            className="pointer-coarse:min-h-11"
            disabled={!onStay}
            onClick={onStay}
          >
            Stay with {source.name}
          </Button>
        }
      />
    </div>
  )
}

/** What does not go along. Hooks are named for every chat of iii's: whether
 *  one is set for this chat, the page doesn't know. */
function staysBehind(
  source: HarnessEntry,
  leftBehind: LeftBehind[],
  profile?: string,
): string {
  if (source.id !== DEFAULT_HARNESS_ID)
    return `${source.name}’s memory of this chat ends, and so does what you always allowed in it. A command it left running may go on.`
  const words = [
    ...leftBehindWords(leftBehind, profile),
    'any hooks of this chat',
  ]
  const list = new Intl.ListFormat('en-GB').format(words)
  return `${list.charAt(0).toUpperCase()}${list.slice(1)} stay with ${source.name}, and what you always allowed in this chat ends.`
}

function HandoffEndpoint({
  harness,
  agent,
}: {
  harness: HarnessEntry
  agent: HandoverAgent
}) {
  const more = [
    agent.model ?? (agent.modelId && modelNameOfId(agent.modelId)),
    agent.account ? `account ${agent.account}` : undefined,
  ].filter(Boolean)
  return (
    <span className="inline-flex min-w-0 items-start gap-1.5">
      {/* As high as one line of the text, so a long name wraps below it. */}
      <span className="flex h-lh shrink-0 items-center">
        <HarnessMark harness={harness} />
      </span>
      <span className="min-w-0 wrap-anywhere">
        <span className="font-medium text-ink">{harness.name}</span>
        {more.map((part) => ` · ${part}`)}
      </span>
    </span>
  )
}

/** Why it failed, and who has the chat. */
function failureNote(
  { moved, now, reason }: Handover,
  source: HarnessEntry,
  target: HarnessEntry,
  nameOf: (id: string) => string,
): string {
  const where = moved
    ? now
      ? `The chat went to ${nameOf(now)}.`
      : null
    : now
      ? `The chat stayed with ${nameOf(now)}.`
      : `It is not known whether the chat is with ${source.name} or ${target.name}: its next message shows it.`
  const why = reason && !/[.!?…]$/.test(reason) ? `${reason}.` : reason
  return [why, where].filter(Boolean).join(' ')
}
