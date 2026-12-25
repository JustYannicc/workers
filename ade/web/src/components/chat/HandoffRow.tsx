/*
 * From T3 Code (`HandoffRow` and `HandoffEndpoint` in
 * `apps/web/src/components/chat/V2LifecycleRow.tsx`). Changed here: the
 * harness's own logo and name stand before the model, as text and not in a
 * tooltip, since the whole line is one button; and the line says how the
 * handover stands.
 * Copyright (c) 2026 T3 Tools Inc. MIT License, see `ade/NOTICE`.
 */
import { ArrowLeftRight, ArrowRight } from '@iii-workers/icons'
import { useContext } from 'react'
import {
  BUILT_IN_CATALOG,
  type HarnessCatalog,
  type HarnessEntry,
  harnessEntry,
} from '@/lib/harnesses'
import type {
  Handover,
  HandoverAgent,
  HandoverState,
} from '@/lib/sessions/handover'
import { HandoffDetails } from './HandoffDetails'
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
          <span className="inline-flex min-w-0 flex-wrap items-center gap-x-1.5">
            <span className="sr-only"> from </span>
            <HandoffEndpoint harness={source} agent={handover.oldAgent} />
            <span className="inline-flex min-w-0 items-start gap-1.5">
              <span className="flex h-lh shrink-0 items-center">
                <ArrowRight aria-hidden className="size-4 shrink-0" />
              </span>
              <span className="sr-only"> to </span>
              <HandoffEndpoint harness={target} agent={handover.newAgent} />
            </span>
          </span>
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
