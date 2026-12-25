// Copyright (c) 2026 T3 Tools Inc. MIT License (ade/NOTICE). From T3 Code's
// AddProviderInstanceDialog and AcpRegistrySearchStep: one place for all that
// can be added, the main ones first and the ACP registry with its search
// behind "Show more". Reads iii's workers, says why an agent can't be added,
// and "Add" leads to a page about the agent instead of downloading it.

import { formatDateTime } from '@iii-dev/console-ui/format'
import { useDateTimeFormat } from '@iii-dev/console-ui/hooks'
import { type ReactNode, useId, useState } from 'react'
import { AddProviderPanel } from '@/components/chat/AddProviderPanel'
import { HarnessMark } from '@/components/chat/HarnessMark'
import { Button } from '@/components/shadcn/button'
import { SearchField } from '@/components/ui/SearchField'
import * as W from '@/lib/agent-registry-words'
import type { RegistryAgent } from '@/lib/backend/acp-registry'
import type { AcpAgentRow } from '@/lib/backend/acp-sign-in'
import { type HarnessEntry, harnessStateLabel } from '@/lib/harnesses'
import { cn } from '@/lib/utils'
import type { useRegistrySearch } from './use-registry-search'

/** The agents most people look for, by the registry's ids, in this order. */
const MAIN = [
  'opencode',
  'gemini',
  'github-copilot-cli',
  'grok-build',
  'kimi-code',
  'qwen-code',
]

export interface Waiting {
  harness: HarnessEntry
  agent: AcpAgentRow | undefined
}

export function AddStep({
  search,
  agents,
  added,
  waiting,
  onPick,
  onSignIn,
  onConfigureProvider,
  onProviders,
}: {
  search: ReturnType<typeof useRegistrySearch>
  /** Whether this engine has a worker that installs agents. */
  agents: boolean
  /** The ids of the agents iii installed. */
  added: ReadonlySet<string>
  /** The harnesses this computer has that aren't ready. */
  waiting: Waiting[]
  onPick: (agent: RegistryAgent) => void
  onSignIn: (agent: AcpAgentRow) => void
  onConfigureProvider: (id: string) => void
  /** To the model providers that are there already. */
  onProviders: () => void
}) {
  const { list, error, pending, query } = search
  const [all, setAll] = useState(false)
  const [providers, setProviders] = useState<number | null>(null)
  const [busy, setBusy] = useState(false)
  // The list's date follows the person's own format.
  useDateTimeFormat()
  const words = query.trim().toLowerCase().split(/\s+/).filter(Boolean)
  const searching = words.length > 0
  const here = waiting.filter(({ harness }) =>
    words.every((word) => harness.name.toLowerCase().includes(word)),
  )
  const rows = list?.agents ?? []
  const main = MAIN.flatMap((id) => rows.filter((agent) => agent.id === id))
  const rest = rows.filter((agent) => !main.includes(agent))
  const agentRows = (shown: RegistryAgent[]) =>
    shown.map((agent) => (
      <AgentRow
        key={agent.id}
        agent={agent}
        state={
          added.has(agent.id) ? W.ADDED : agent.present ? W.HERE : undefined
        }
        disabled={busy}
        onPick={onPick}
      />
    ))
  const problem = error ? (
    <p role="alert" className="text-sm text-alert">
      {error}
    </p>
  ) : list?.problem ? (
    <p className="text-sm text-warn">
      {list.problem} {W.oldList(formatDateTime(list.readAt))}
    </p>
  ) : null
  const more = list && list.more > 0 && (
    <p className="pt-3 text-sm text-ink-faint">{W.more(list.more)}</p>
  )
  const nothing =
    searching &&
    !pending &&
    here.length === 0 &&
    (!agents || (!error && rows.length === 0)) &&
    providers === 0
  return (
    <div className="flex min-h-0 flex-1 flex-col gap-3">
      <form
        className="px-5"
        onSubmit={(event) => {
          event.preventDefault()
          search.submit()
        }}
      >
        <SearchField
          aria-label={W.SEARCH_LABEL}
          autoFocus
          enterKeyHint="search"
          maxLength={200}
          placeholder={W.SEARCH}
          // What is being added can't be filtered away.
          readOnly={busy}
          value={query}
          onChange={search.type}
        />
      </form>
      <div role="status" className="sr-only">
        {nothing
          ? W.NONE_TITLE
          : agents && pending
            ? W.SEARCHING
            : agents && list
              ? `${rows.length} ${rows.length === 1 ? 'agent' : 'agents'} found.`
              : ''}
      </div>
      <div
        className={cn(
          'flex min-h-0 flex-1 flex-col gap-6 overflow-y-auto overscroll-contain px-5 pt-1 pb-5 transition-opacity',
          agents && pending && list && 'opacity-60',
        )}
      >
        {here.length > 0 ? (
          <Group title={W.WAITING}>
            <ul className="divide-y divide-border">
              {here.map(({ harness, agent }) => (
                <WaitingRow
                  key={harness.id}
                  harness={harness}
                  agent={agent}
                  onSignIn={onSignIn}
                />
              ))}
            </ul>
          </Group>
        ) : null}
        {agents && (!searching || rows.length > 0 || problem) ? (
          <Group title={W.AGENTS}>
            {problem}
            {list ? (
              <ul className="divide-y divide-border">
                {agentRows(searching ? rows : main)}
              </ul>
            ) : pending ? (
              <p className="py-3 text-sm text-ink-faint">{W.SEARCHING}</p>
            ) : null}
            {searching ? more : null}
          </Group>
        ) : null}
        <Group
          title={W.PROVIDERS}
          hidden={searching && providers === 0}
          action={
            searching ? null : (
              <Button
                type="button"
                size="sm"
                variant="quiet"
                disabled={busy}
                onClick={onProviders}
              >
                {W.OWN_PROVIDERS}
              </Button>
            )
          }
        >
          <AddProviderPanel
            flow
            query={query}
            onMatchCount={setProviders}
            onBusyChange={setBusy}
            onConfigureProvider={onConfigureProvider}
          />
        </Group>
        {agents && !searching && rest.length > 0 ? (
          <Group title={W.REST}>
            {all ? (
              <>
                <ul className="divide-y divide-border">{agentRows(rest)}</ul>
                {more}
              </>
            ) : (
              <Button
                type="button"
                variant="outline"
                className="self-start"
                onClick={() => setAll(true)}
              >
                {W.showRest(rest.length)}
              </Button>
            )}
          </Group>
        ) : null}
        {nothing ? (
          <div className="flex min-h-28 flex-col items-center justify-center rounded-lg border border-dashed border-border px-4 text-center">
            <p className="text-sm font-medium text-ink">{W.NONE_TITLE}</p>
            <p className="mt-1 text-sm text-ink-faint">{W.NONE_BODY}</p>
          </div>
        ) : null}
      </div>
    </div>
  )
}

/** `hidden`: still there, as what is in it says whether anything fits. */
function Group({
  title,
  action,
  hidden = false,
  children,
}: {
  title: string
  action?: ReactNode
  hidden?: boolean
  children: ReactNode
}) {
  const id = useId()
  return (
    <section
      aria-labelledby={id}
      hidden={hidden}
      className={hidden ? 'hidden' : 'flex min-w-0 flex-col gap-1'}
    >
      <div className="flex min-h-control-sm items-center justify-between gap-3">
        <h3 id={id} className="text-sm text-ink-faint">
          {title}
        </h3>
        {action}
      </div>
      {children}
    </section>
  )
}

function Row({
  id,
  mark,
  faint = false,
  title,
  text,
  whole = false,
  children,
}: {
  id: string
  mark: ReactNode
  faint?: boolean
  title: ReactNode
  text: ReactNode
  /** The text is a reason, which is read in full. */
  whole?: boolean
  children: ReactNode
}) {
  return (
    <li
      data-registry-agent={id}
      className="flex min-w-0 items-center gap-3 py-3"
    >
      <span className={cn('flex shrink-0', faint && 'opacity-50')}>{mark}</span>
      <div className="min-w-0 flex-1">
        <h4
          className={cn(
            'truncate text-sm font-medium',
            faint ? 'text-ink-faint' : 'text-ink',
          )}
        >
          {title}
        </h4>
        <p
          className={cn(
            'text-sm text-ink-faint',
            whole ? 'text-pretty' : 'truncate',
          )}
        >
          {text}
        </p>
      </div>
      {children}
    </li>
  )
}

function WaitingRow({
  harness,
  agent,
  onSignIn,
}: Waiting & { onSignIn: (agent: AcpAgentRow) => void }) {
  return (
    <Row
      id={harness.id}
      mark={<HarnessMark harness={harness} className="size-6" />}
      title={harness.name}
      text={
        agent?.canSignIn
          ? harness.description
          : (harness.detail ?? harnessStateLabel(harness, ''))
      }
      whole={!agent?.canSignIn}
    >
      {agent?.canSignIn ? (
        <Button
          type="button"
          size="sm"
          variant="outline"
          aria-label={`Sign in to ${harness.name}`}
          onClick={() => onSignIn(agent)}
        >
          Sign in
        </Button>
      ) : null}
    </Row>
  )
}

function AgentRow({
  agent,
  state,
  disabled,
  onPick,
}: {
  agent: RegistryAgent
  /** Why there is nothing to add: it is there already. */
  state: string | undefined
  disabled: boolean
  onPick: (agent: RegistryAgent) => void
}) {
  const refusal = state ? null : agent.refusal
  return (
    <Row
      id={agent.id}
      mark={<HarnessMark harness={agent} className="size-6" />}
      faint={refusal !== null}
      title={
        <>
          {agent.name}{' '}
          <span className="font-normal text-ink-faint tabular-nums">
            {agent.version}
          </span>
        </>
      }
      text={refusal ?? agent.description}
      whole={refusal !== null}
    >
      {state ? (
        <span className="shrink-0 text-sm text-ink-faint">{state}</span>
      ) : refusal ? null : (
        <Button
          type="button"
          size="sm"
          variant="outline"
          aria-label={`Add ${agent.name}`}
          disabled={disabled}
          onClick={() => onPick(agent)}
        >
          Add
        </Button>
      )}
    </Row>
  )
}
