// Copyright (c) 2026 T3 Tools Inc. MIT License (ade/NOTICE). From T3 Code's
// AcpRegistrySearchStep: reads iii's acp-client, says why an agent can't be
// added, and "Add" leads to a page about the agent instead of downloading it.

import { formatDateTime } from '@iii-dev/console-ui/format'
import { useDateTimeFormat } from '@iii-dev/console-ui/hooks'
import { HarnessMark } from '@/components/chat/HarnessMark'
import { Button } from '@/components/shadcn/button'
import { SearchField } from '@/components/ui/SearchField'
import * as W from '@/lib/agent-registry-words'
import type { RegistryAgent } from '@/lib/backend/acp-registry'
import { cn } from '@/lib/utils'
import type { useRegistrySearch } from './use-registry-search'

export function RegistrySearchStep({
  search,
  added,
  onPick,
}: {
  search: ReturnType<typeof useRegistrySearch>
  /** The ids of the agents iii installed. */
  added: ReadonlySet<string>
  onPick: (agent: RegistryAgent) => void
}) {
  const { list, error, pending } = search
  // The list's date follows the person's own format.
  useDateTimeFormat()
  const count = list?.agents.length ?? 0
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
          aria-label="Search the agents of the registry"
          autoFocus
          enterKeyHint="search"
          maxLength={200}
          placeholder={W.SEARCH}
          value={search.query}
          onChange={search.type}
        />
      </form>
      <div role="status" className="sr-only">
        {pending
          ? W.SEARCHING
          : list
            ? `${count} ${count === 1 ? 'agent' : 'agents'} found.`
            : ''}
      </div>
      {error ? (
        <p role="alert" className="px-5 text-sm text-alert">
          {error}
        </p>
      ) : list?.problem ? (
        <p className="px-5 text-sm text-warn">
          {list.problem} {W.oldList(formatDateTime(list.readAt))}
        </p>
      ) : null}
      {list ? (
        count === 0 ? (
          <div className="mx-5 mb-5 flex min-h-28 flex-col items-center justify-center rounded-lg border border-dashed border-border px-4 text-center">
            <p className="text-sm font-medium text-ink">{W.NONE_TITLE}</p>
            <p className="mt-1 text-sm text-ink-faint">{W.NONE_BODY}</p>
          </div>
        ) : (
          <div
            className={cn(
              'min-h-0 flex-1 overflow-y-auto overscroll-contain px-5 pb-4 transition-opacity',
              pending && 'opacity-60',
            )}
          >
            <ul className="divide-y divide-border">
              {list.agents.map((agent) => (
                <AgentRow
                  key={agent.id}
                  agent={agent}
                  state={
                    added.has(agent.id)
                      ? W.ADDED
                      : agent.present
                        ? W.HERE
                        : null
                  }
                  onPick={onPick}
                />
              ))}
            </ul>
            {list.more > 0 ? (
              <p className="pt-3 text-sm text-ink-faint">{W.more(list.more)}</p>
            ) : null}
          </div>
        )
      ) : pending ? (
        <p className="flex min-h-28 items-center justify-center text-sm text-ink-faint">
          {W.SEARCHING}
        </p>
      ) : null}
    </div>
  )
}

function AgentRow({
  agent,
  state,
  onPick,
}: {
  agent: RegistryAgent
  /** Why there is nothing to add: it is there already. */
  state: string | null
  onPick: (agent: RegistryAgent) => void
}) {
  const refusal = state ? null : agent.refusal
  return (
    <li
      data-registry-agent={agent.id}
      className="flex min-w-0 items-center gap-3 py-3"
    >
      <span className={cn('flex shrink-0', refusal && 'opacity-50')}>
        <HarnessMark harness={agent} className="size-6" />
      </span>
      <div className="min-w-0 flex-1">
        <h3
          className={cn(
            'truncate text-sm font-medium',
            refusal ? 'text-ink-faint' : 'text-ink',
          )}
        >
          {agent.name}{' '}
          <span className="font-normal text-ink-faint tabular-nums">
            {agent.version}
          </span>
        </h3>
        <p
          className={cn(
            'text-sm text-ink-faint',
            // The reason is read in full.
            refusal ? 'text-pretty' : 'truncate',
          )}
        >
          {refusal ?? agent.description}
        </p>
      </div>
      {state ? (
        <span className="shrink-0 text-sm text-ink-faint">{state}</span>
      ) : refusal ? null : (
        <Button
          type="button"
          size="sm"
          variant="outline"
          aria-label={`Add ${agent.name}`}
          onClick={() => onPick(agent)}
        >
          Add
        </Button>
      )}
    </li>
  )
}
