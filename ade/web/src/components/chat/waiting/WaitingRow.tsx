import {
  Bot,
  CircleDashed,
  Clock,
  Globe,
  Hourglass,
  MessageCircleQuestionMark,
  Radar,
  ShieldQuestion,
  Terminal,
  TriangleAlert,
} from '@iii-workers/icons'
import { Fragment, type ReactNode, useState } from 'react'
import { ConfirmDialog } from '@/components/ui/ConfirmDialog'
import { Pressable } from '@/components/ui/Pressable'
import type { LimitWaitEntry } from '@/hooks/use-limit-wait-entry'
import { cn } from '@/lib/utils'
import { formatClock } from '../background/background-items'
import {
  type BackgroundStore,
  useBackgroundSnapshot,
} from '../background/background-store'
import { useClock } from '../background/use-clock'
import {
  InlineButton,
  ThreadNow,
  type ThreadNowItem,
  useThreadNowDisclosure,
} from './ThreadNow'
import type { Waiting } from './use-waiting'
import {
  beforeTurn,
  clockTime,
  counted,
  kindWord,
  needingYou,
  uncheckedWords,
  type WaitingEntry,
  workLine,
} from './waiting-list'

const ICONS: Record<string, typeof Terminal> = {
  subagent: Bot,
  command: Terminal,
  server: Globe,
  monitor: Radar,
  timer: Clock,
}
const STATE_WORDS = {
  waiting: 'Waiting',
  running: 'Running',
  needs_you: 'Needs you',
  stuck: 'Stuck',
}

/** How long something lasts, ticking on the harness's clock. */
function Elapsed({ since, skewMs }: { since: number; skewMs: number }) {
  const now = useClock(true, skewMs)
  return <span className="tabular-nums">{formatClock(now - since)}</span>
}

function EntryIcon({ entry }: { entry: WaitingEntry }) {
  const Icon = ICONS[entry.kind] ?? CircleDashed
  return <Icon aria-hidden className="size-4 shrink-0" />
}

/** Whether the line says all that Details would, and stops what it could. */
const repeats = (entries: readonly WaitingEntry[]) =>
  entries.length === 1 &&
  !entries[0].askFirst &&
  ['timer', 'observer'].includes(entries[0].kind)

function DetailsTrigger({ hidden }: { hidden: boolean }) {
  const { open, setOpen, panelId } = useThreadNowDisclosure()
  return (
    <InlineButton
      aria-expanded={open}
      aria-controls={open ? panelId : undefined}
      className={cn(
        hidden && !open && 'hidden group-data-text-cut-off/now:inline-flex',
      )}
      onClick={() => setOpen(!open)}
    >
      {open ? 'Hide' : 'Details'}
    </InlineButton>
  )
}

interface DetailsProps {
  entries: readonly WaitingEntry[]
  skewMs: number
  stopping: ReadonlySet<string>
  canStop: boolean
  onOpen: (entry: WaitingEntry) => (() => void) | undefined
  onStop: (entry: WaitingEntry) => void
}

function Details({
  entries,
  skewMs,
  stopping,
  canStop,
  onOpen,
  onStop,
}: DetailsProps) {
  const { panelId } = useThreadNowDisclosure()
  return (
    <ul
      id={panelId}
      aria-label="What goes on"
      className="mt-1 max-h-96 overflow-y-auto"
    >
      {entries.map((entry, index) => {
        const open = onOpen(entry)
        const name = entry.title ?? kindWord(entry.kind)
        const words = (
          <>
            <EntryIcon entry={entry} />
            {/* In full: this is where a title the line cuts off is read. */}
            <span dir="auto" className="wrap-anywhere min-w-0">
              {name}
              {entry.stopError ? (
                <span className="text-alert">
                  {' '}
                  Couldn't stop: {entry.stopError}
                </span>
              ) : null}
            </span>
          </>
        )
        return (
          <li
            key={entry.id}
            data-waiting-entry={entry.id}
            className="relative flex min-h-7 min-w-0 items-center gap-2 ps-6 text-ink-faint text-sm pointer-coarse:min-h-11"
          >
            {/* One group, so the lines never double where they meet. */}
            <span
              aria-hidden
              className="pointer-events-none absolute start-2 -top-px bottom-0 w-3 opacity-45"
            >
              {index === entries.length - 1 ? null : (
                <span className="absolute inset-y-0 start-0 border-current border-s" />
              )}
              <span className="absolute start-0 top-0 h-[calc(50%+1px)] w-full rounded-es-md border-current border-s border-b" />
            </span>
            {open ? (
              <Pressable
                className="flex min-w-0 flex-1 cursor-pointer items-center gap-1.5 rounded-xs text-start hover:text-ink"
                onClick={open}
              >
                {words}
              </Pressable>
            ) : (
              <span className="flex min-w-0 flex-1 items-center gap-1.5">
                {words}
              </span>
            )}
            <span
              className={cn('shrink-0', entry.state === 'stuck' && 'text-warn')}
            >
              {STATE_WORDS[entry.state]}
            </span>
            {entry.sinceMs !== undefined ? (
              <Elapsed since={entry.sinceMs} skewMs={skewMs} />
            ) : null}
            {canStop && entry.canStop ? (
              <InlineButton
                aria-label={`${stopping.has(entry.id) ? 'Stopping' : 'Stop'} ${name}`}
                disabled={stopping.has(entry.id)}
                onClick={() => onStop(entry)}
              >
                {stopping.has(entry.id) ? 'Stopping…' : 'Stop'}
              </InlineButton>
            ) : null}
          </li>
        )
      })}
    </ul>
  )
}

export interface WaitingRowProps {
  conversationId: string
  waiting: Waiting
  /** The chat stands at its usage limit. */
  limit: LimitWaitEntry | null
  /** A turn runs. What it started is its own to show, and Stop belongs to it. */
  running: boolean
  readOnly: boolean
  onOpenSession?: (sessionId: string) => void
  /** The sub-agents whose approval stands as a card in this chat already. */
  approvalsHere?: ReadonlySet<string>
  /** Another harness's commands and their output, where its worker keeps it. */
  background?: BackgroundStore | null
}

/**
 * The end of the chat: the sub-agent that needs the person, a usage limit, and
 * what goes on without them. Nothing while there is nothing, no word like
 * "idle".
 */
export function WaitingRow({
  conversationId,
  waiting,
  limit,
  running,
  readOnly,
  onOpenSession,
  approvalsHere,
  background = null,
}: WaitingRowProps) {
  const [asking, setAsking] = useState<WaitingEntry | null>(null)
  const { items } = useBackgroundSnapshot(background)
  const { list, stopping, stopError, stop } = waiting
  const entries = shownEntries(waiting, running)
  const skewMs = list?.skewMs ?? 0

  const asks = needingYou(entries, conversationId).filter(
    ({ kind, sessionId }) =>
      kind !== 'approval' || !approvalsHere?.has(sessionId ?? ''),
  )
  const open = (entry: WaitingEntry) => {
    const { sessionId } = entry
    if (sessionId && sessionId !== conversationId && onOpenSession)
      return () => onOpenSession(sessionId)
    const id = entry.id.replace(/^command:/, '')
    return background && items.some((item) => item.id === id)
      ? () => background.openView(id)
      : undefined
  }
  const [first] = asks
  const attention: ThreadNowItem | null = first
    ? {
        id: 'needs-you',
        icon:
          first.kind === 'approval' ? (
            <ShieldQuestion className="text-accent" />
          ) : (
            <MessageCircleQuestionMark className="text-accent" />
          ),
        title:
          asks.length === 1
            ? first.kind === 'approval'
              ? 'A sub-agent needs your approval'
              : first.kind === 'question'
                ? 'A sub-agent asks you'
                : 'A sub-agent needs you'
            : `${asks.length} sub-agents need you`,
        // By the sub-agent's name where the list has it, else by its question.
        description: asks.map((entry, index) => {
          const agent = entries.find(
            (other) =>
              other.kind === 'subagent' && other.sessionId === entry.sessionId,
          )
          const several = asks.length > 1
          const name = (several ? agent?.title : undefined) ?? entry.title
          if (!name) return null
          return (
            <Fragment key={entry.id}>
              {index > 0 ? ', ' : null}
              {several && onOpenSession ? (
                <InlineButton tone="muted" onClick={open(entry)}>
                  {name}
                </InlineButton>
              ) : (
                name
              )}
            </Fragment>
          )
        }),
        actions: onOpenSession ? (
          <InlineButton onClick={open(first)}>
            {first.kind === 'approval'
              ? 'Open approval'
              : first.kind === 'question'
                ? 'Open question'
                : 'Open'}
          </InlineButton>
        ) : undefined,
      }
    : null

  const lines: ThreadNowItem[] = []
  if (limit) {
    lines.push({
      id: 'limit',
      icon: <Hourglass />,
      title: limit.line,
      wraps: true,
      live: true,
      problem: limit.error ?? undefined,
      actions: readOnly
        ? undefined
        : limit.actions.map(({ action, label }, place) => (
            <InlineButton
              // By its place: a press replaces the buttons, and the focus stays
              // on the one that stands there next.
              // biome-ignore lint/suspicious/noArrayIndexKey: as above
              key={place}
              disabled={limit.busy}
              onClick={() => void limit.press(action)}
            >
              {label}
            </InlineButton>
          )),
    })
  }

  const work = entries.filter((entry) => entry.state !== 'needs_you')
  const line = workLine(work, Date.now() + skewMs)
  const unchecked = uncheckedWords(list?.unknown ?? [])
  if (line) {
    // Servers run on: whoever wants one gone stops it by name.
    const stoppable = work.filter(
      (entry) => entry.canStop && !entry.askFirst && entry.kind !== 'server',
    )
    const isStopping =
      stoppable.length > 0 && stoppable.every(({ id }) => stopping.has(id))
    const stopFailed =
      stopError?.why ?? work.find((entry) => entry.stopError)?.stopError
    const notes = [
      line.detail,
      stopFailed ? `Couldn't stop: ${stopFailed}` : undefined,
      unchecked ?? undefined,
    ].filter((note) => note !== undefined)
    lines.push({
      id: 'work',
      icon: lineIcon(line.about, line.state),
      title: line.title,
      description:
        notes.length > 0
          ? notes.map((note, index) => (
              <Fragment key={note}>
                {index > 0 ? ' · ' : null}
                {note}
              </Fragment>
            ))
          : undefined,
      clock:
        line.sinceMs !== undefined ? (
          <Elapsed since={line.sinceMs} skewMs={skewMs} />
        ) : undefined,
      actions: (
        <>
          <DetailsTrigger hidden={repeats(work)} />
          {readOnly || stoppable.length === 0 ? null : (
            <InlineButton
              // It can end several things, and more buttons called Stop stand
              // in Details: its name says what ends.
              aria-label={`${isStopping ? 'Stopping' : 'Stop'} ${
                stoppable.length === 1
                  ? (stoppable[0].title ?? kindWord(stoppable[0].kind))
                  : counted(stoppable)
              }`}
              disabled={running || isStopping}
              onClick={() => void stop(stoppable)}
            >
              {isStopping ? 'Stopping…' : 'Stop'}
            </InlineButton>
          )}
        </>
      ),
      details: (
        <Details
          entries={work}
          skewMs={skewMs}
          stopping={stopping}
          canStop={!readOnly}
          onOpen={open}
          onStop={(entry) =>
            entry.askFirst ? setAsking(entry) : void stop([entry])
          }
        />
      ),
    })
  } else if (unchecked) {
    lines.push({
      id: 'unchecked',
      icon: <TriangleAlert />,
      title: unchecked,
    })
  }

  return (
    <>
      <ThreadNow attention={attention} lines={lines} />
      <ConfirmDialog
        open={asking !== null}
        onOpenChange={(isOpen) => {
          if (!isOpen) setAsking(null)
        }}
        title={`Stop ${asking?.title ?? 'it'}?`}
        description="Something iii didn't start ends with it."
        confirmLabel="Stop"
        tone="danger"
        onConfirm={async () => {
          if (asking) await stop([asking], true)
        }}
      />
    </>
  )
}

function lineIcon(
  about: readonly WaitingEntry[],
  state: 'waiting' | 'running' | 'stuck',
): ReactNode {
  if (state === 'stuck') return <TriangleAlert className="text-warn" />
  const [only] = about
  return about.every((entry) => entry.kind === only.kind) ? (
    <EntryIcon entry={only} />
  ) : (
    <CircleDashed />
  )
}

/** The list, without what the running turn started itself. */
function shownEntries({ list }: Waiting, running: boolean): WaitingEntry[] {
  if (!list) return []
  return running && list.turnStartedMs !== undefined
    ? beforeTurn(list.entries, list.turnStartedMs)
    : list.entries
}

/** What the button that jumps to the end says while the row is out of sight. */
export function waitingSummary(
  waiting: Waiting,
  conversationId: string,
  running: boolean,
): string | null {
  const entries = shownEntries(waiting, running)
  if (needingYou(entries, conversationId).length > 0) return 'Waits for you'
  const line = workLine(
    entries.filter((entry) => entry.state !== 'needs_you'),
    Date.now(),
  )
  if (line?.state !== 'waiting') return null
  const until = line.about.length === 1 ? line.about[0].untilMs : undefined
  return until && line.about[0].kind === 'timer'
    ? `Waiting until ${clockTime(until, Date.now())}`
    : 'Waiting'
}
