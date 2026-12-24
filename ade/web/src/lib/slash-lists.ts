import { useCallback, useMemo, useSyncExternalStore } from 'react'
import { isFunctionNotFound } from '@/lib/errors'
import { DEFAULT_HARNESS_ID } from '@/lib/harnesses'
import {
  COMPACT_COMMAND,
  fetchHarnessCommands,
  fetchSkillEntries,
  mergeSlashEntries,
  SLASH_COMMANDS,
  type SlashCommand,
} from '@/lib/slash-commands'
import {
  type FoundWorkerCommand,
  fetchWorkerCommands,
  findWorkerCommand,
  type WorkerCommand,
  workerCommandText,
} from '@/lib/worker-commands'

/**
 * What the `/` menu lists: iii's own commands, those of the chat's harness, of
 * the workers, and the skills. Those that are fetched are kept for every
 * composer of the page, so a menu opens with what is known and a failed read
 * costs nothing.
 */

/** A list this old is read again when a menu opens. */
const FRESH_MS = 30_000

interface SlashList<Entry = SlashCommand> {
  /** What the last read that worked brought. */
  entries: Entry[] | null
  /** The last read failed; `entries` are from before it. */
  failed: boolean
  loading: boolean
  readAt: number
}

const NOTHING: SlashList<never> = {
  entries: null,
  failed: false,
  loading: false,
  readAt: Number.NEGATIVE_INFINITY,
}
const SKILLS = 'skills'
const WORKERS = 'workers'
const NO_COMMANDS: readonly SlashCommand[] = []
/** By source: `skills`, or a harness's id behind `harness:`. */
const lists = new Map<string, SlashList<SlashCommand | WorkerCommand>>()
const listeners = new Set<() => void>()

function subscribe(listener: () => void) {
  listeners.add(listener)
  return () => {
    listeners.delete(listener)
  }
}

function put(
  source: string,
  patch: Partial<SlashList<SlashCommand | WorkerCommand>>,
) {
  lists.set(source, { ...(lists.get(source) ?? NOTHING), ...patch })
  for (const listener of listeners) listener()
}

async function refresh(
  source: string,
  read: () => Promise<(SlashCommand | WorkerCommand)[]>,
) {
  const list = lists.get(source) ?? NOTHING
  if (list.loading || Date.now() - list.readAt < FRESH_MS) return
  put(source, { loading: true })
  try {
    const entries = await read()
    put(source, {
      entries,
      failed: false,
      loading: false,
      readAt: Date.now(),
    })
  } catch (error) {
    // An engine that never had this list has nothing to say about it.
    const never = !list.entries && isFunctionNotFound(error)
    put(source, { failed: !never, loading: false })
  }
}

/** `source` holds entries of this kind only: each is filled by one reader. */
function listOf<Entry = SlashCommand>(source: string): SlashList<Entry> {
  return (lists.get(source) as SlashList<Entry> | undefined) ?? NOTHING
}

function useList<Entry = SlashCommand>(source: string): SlashList<Entry> {
  return useSyncExternalStore(
    subscribe,
    () => listOf<Entry>(source),
    () => NOTHING,
  )
}

function agentOf(harness: string | undefined): string | null {
  return harness && harness !== DEFAULT_HARNESS_ID ? harness : null
}

/** The names that iii and the chat's agent have: a worker's own gives way. */
function takenNames(
  page: readonly SlashCommand[],
  agent: readonly SlashCommand[] | null,
): Set<string> {
  return new Set(
    [...page, ...SLASH_COMMANDS, ...(agent ?? [])].map(
      (entry) => entry.command,
    ),
  )
}

/** The worker command `text` leads with in a chat of `harness`, by the lists
 *  the menu last read. */
export function findListedWorkerCommand(
  text: string,
  harness: string | undefined,
  page: readonly SlashCommand[],
): FoundWorkerCommand | null {
  const all = listOf<WorkerCommand>(WORKERS).entries
  if (!all) return null
  const agent = agentOf(harness)
  const own = agent ? listOf(`harness:${agent}`).entries : null
  return findWorkerCommand(text, all, takenNames(page, own))
}

export interface SlashEntries {
  entries: SlashCommand[]
  /** What the menu still has to say about its lists. */
  note: string | null
  /** A menu opened: reads what is missing or old. */
  refresh: () => void
}

/**
 * The menu's entries in a chat of `harness`. `compact`: iii's `/compact` works
 * there. `page`: the commands the page around the composer carries out.
 * `leads`: the `/` starts the message; behind other words only skills and what
 * says so (`anywhere`) do anything.
 */
export function useSlashEntries({
  harness,
  compact,
  page = NO_COMMANDS,
  leads,
}: {
  harness: string | undefined
  compact: boolean
  page?: readonly SlashCommand[]
  leads: boolean
}): SlashEntries {
  const other = agentOf(harness)
  const skills = useList(SKILLS)
  const own = useList(`harness:${other ?? ''}`)
  const workers = useList<WorkerCommand>(WORKERS)
  const entries = useMemo(() => {
    if (!leads) {
      return [
        ...page.filter((entry) => entry.anywhere),
        ...(skills.entries ?? []),
      ]
    }
    const commands = other ? (own.entries ?? []) : []
    const taken = takenNames(page, commands)
    const all = workers.entries ?? []
    const brought = all.map(
      (command): SlashCommand => ({
        command: workerCommandText(command, all, taken),
        description: command.description,
        origin: { kind: 'worker', label: command.worker },
        text: true,
      }),
    )
    return mergeSlashEntries(
      [...commands, ...brought, ...(skills.entries ?? [])],
      [
        ...page,
        ...SLASH_COMMANDS.filter(
          (entry) => compact || entry.command !== COMPACT_COMMAND,
        ),
      ],
    )
  }, [
    other,
    own.entries,
    workers.entries,
    skills.entries,
    compact,
    page,
    leads,
  ])
  const refreshAll = useCallback(() => {
    void refresh(SKILLS, fetchSkillEntries)
    void refresh(WORKERS, fetchWorkerCommands)
    if (other) {
      void refresh(`harness:${other}`, () => fetchHarnessCommands(other))
    }
  }, [other])
  const missing = [
    ...(skills.failed ? ['your skills'] : []),
    ...(other && own.failed && leads ? ["this agent's commands"] : []),
    ...(workers.failed && leads ? ["the workers' commands"] : []),
  ]
  const loading =
    (skills.loading && !skills.entries) ||
    (Boolean(other) && leads && own.loading && !own.entries)
  const note =
    missing.length > 0
      ? `Could not load ${missing.join(' and ')}. Open the menu again to retry.`
      : loading
        ? 'Loading more…'
        : null
  return { entries, note, refresh: refreshAll }
}
