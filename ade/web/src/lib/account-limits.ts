/**
 * How much of a plan is used, for `/usage-limits`: the harness's one contract
 * for the accounts of every agent (`harness::accounts::list`), read and worded.
 * The pace rules are T3 Code's (`packages/shared/src/usageLimits.ts`).
 */
import type { UsageLimit } from '@/lib/backend/claude-accounts'
import {
  FIVE_HOURS,
  percent,
  RESET_SINCE_READ,
  resetCompact,
  THIS_WEEK,
  type TimeStyle,
} from '@/lib/claude-accounts-words'
import type { IiiClient } from '@/lib/iii-client'

export const ACCOUNTS_LIST_FUNCTION_ID = 'harness::accounts::list'
export const ACCOUNTS_USAGE_FUNCTION_ID = 'harness::accounts::usage::read'

const HOUR = 3_600_000
const LENGTH_MS = { five_hour: 5 * HOUR, week: 7 * 24 * HOUR } as const

export interface LimitWindowReading extends UsageLimit {
  kind: keyof typeof LENGTH_MS
  /** "5 hours", "This week · Opus", "Gemini · This week". */
  label: string
}

export interface AccountLimits {
  id: string
  name: string
  plan: string | null
  /** Null: nobody has read its figures yet, or there are none to tell. */
  usage: {
    asOfMs: number
    windows: LimitWindowReading[]
    /** The latest reading failed: these are the last good figures. */
    error: string | null
  } | null
}

/** One kind of account: Claude Code's, Codex's. */
export interface AccountFamily {
  id: string
  name: string
  /** The harnesses, and iii's providers, that run on it. */
  runs: string[]
  defaultAccount: string | null
  accounts: AccountLimits[]
}

type Raw = Record<string, unknown>
const record = (value: unknown): Raw =>
  value && typeof value === 'object' ? (value as Raw) : {}
const rows = (value: unknown): Raw[] =>
  Array.isArray(value) ? value.map(record) : []
const word = (value: unknown): string | null =>
  typeof value === 'string' && value !== '' ? value : null
const num = (value: unknown): number | null =>
  typeof value === 'number' && Number.isFinite(value) ? value : null

function parseWindow(raw: Raw): LimitWindowReading | null {
  const kind = raw.kind
  const usedPercent = num(raw.used_percent)
  if ((kind !== 'five_hour' && kind !== 'week') || usedPercent === null)
    return null
  const length = kind === 'week' ? THIS_WEEK : FIVE_HOURS
  const group = word(record(raw.group).name)
  const model = word(raw.model)
  return {
    kind,
    label: [group, length, model].filter(Boolean).join(' · '),
    usedPercent,
    resetsAtMs: num(raw.resets_at_ms),
    resetSinceRead: raw.reset_since_read === true,
  }
}

function parseUsage(raw: unknown): AccountLimits['usage'] {
  const usage = record(raw)
  const asOfMs = num(usage.as_of_ms)
  if (asOfMs === null) return null
  return {
    asOfMs,
    windows: rows(usage.windows).flatMap((window) => parseWindow(window) ?? []),
    error: word(record(usage.error).message),
  }
}

export function parseFamilies(answer: unknown): AccountFamily[] {
  return rows(record(answer).harnesses).flatMap((family) => {
    const id = word(family.id)
    if (!id) return []
    const runs = Array.isArray(family.runs) ? family.runs : []
    return [
      {
        id,
        name: word(family.name) ?? id,
        runs: runs.filter((run) => typeof run === 'string'),
        defaultAccount: word(family.default),
        accounts: rows(family.accounts).flatMap((account) => {
          const accountId = word(account.id)
          if (!accountId) return []
          return [
            {
              id: accountId,
              name: word(account.name) ?? accountId,
              plan: word(account.plan) ?? word(record(account.usage).plan),
              usage: parseUsage(account.usage),
            },
          ]
        }),
      },
    ]
  })
}

export async function readFamilies(
  client: IiiClient,
): Promise<AccountFamily[]> {
  return parseFamilies(
    await client.call(ACCOUNTS_LIST_FUNCTION_ID, {}, { timeoutMs: 15_000 }),
  )
}

/** `family` with figures read just now, where its worker reads them that often. */
export async function readUsageNow(
  client: IiiClient,
  family: AccountFamily,
): Promise<AccountFamily> {
  const answer = await client.call(
    ACCOUNTS_USAGE_FUNCTION_ID,
    { harness: family.id, refresh: true },
    { timeoutMs: 20_000 },
  )
  const read = rows(record(answer).harnesses).find((h) => h.id === family.id)
  const usage = new Map(rows(read?.accounts).map((a) => [a.id, a.usage]))
  return {
    ...family,
    accounts: family.accounts.map((account) =>
      usage.has(account.id)
        ? { ...account, usage: parseUsage(usage.get(account.id)) }
        : account,
    ),
  }
}

/** What a chat runs on: iii's loop goes by the provider, any other by itself. */
export function familyOf(
  families: readonly AccountFamily[],
  runsOn: string | null | undefined,
): AccountFamily | null {
  if (!runsOn) return null
  const family = families.find(({ runs }) => runs.includes(runsOn))
  return family && family.accounts.length > 0 ? family : null
}

/** How much of the window is still ahead, 0 to 100; null without its reset. */
export function timeLeft(
  window: LimitWindowReading,
  now: number,
): number | null {
  if (window.resetsAtMs === null || window.resetSinceRead) return null
  const left = (window.resetsAtMs - now) / LENGTH_MS[window.kind]
  return Math.round(Math.max(0, Math.min(1, left)) * 100)
}

export type LimitPace = 'ahead' | 'on' | 'under'

export const PACE_WORDS: Record<LimitPace, string> = {
  ahead: 'Used faster than the time passes',
  on: 'Used about as fast as the time passes',
  under: 'Used slower than the time passes',
}

export function paceOf(
  window: LimitWindowReading,
  now: number,
): LimitPace | null {
  const left = timeLeft(window, now)
  if (left === null) return null
  const gap = window.usedPercent - (100 - left)
  return gap > 5 ? 'ahead' : gap < -5 ? 'under' : 'on'
}

/** "Resets 16:40", or that it has since the reading; null without a time. */
export function windowNote(
  window: LimitWindowReading,
  style: TimeStyle,
): string | null {
  if (window.resetSinceRead) return RESET_SINCE_READ
  if (window.resetsAtMs === null) return null
  return `Resets ${resetCompact(window.resetsAtMs, style)}`
}

/** The whole row as one sentence, for whoever hears it. */
export function windowSpoken(
  window: LimitWindowReading,
  style: TimeStyle,
): string {
  const left = timeLeft(window, style.now)
  return [
    `${window.label}: ${percent(window.usedPercent)}% used`,
    left === null ? null : `${left}% of the time left`,
    windowNote(window, style),
  ]
    .filter(Boolean)
    .join(', ')
}

const OLD_MS = 2 * 60_000

/** What has to stand beside an account's figures: how old they are, or why there are none. */
export function readingNote(
  account: AccountLimits,
  style: TimeStyle,
): string | null {
  const { usage } = account
  if (!usage) return 'Unknown: nobody has read its limits yet.'
  const old = style.now - usage.asOfMs >= OLD_MS
  const minutes = Math.floor((style.now - usage.asOfMs) / 60_000)
  const age =
    minutes < 60
      ? `${minutes} minutes ago`
      : minutes < 120
        ? 'an hour ago'
        : minutes < 48 * 60
          ? `${Math.floor(minutes / 60)} hours ago`
          : `${Math.floor(minutes / 1440)} days ago`
  if (usage.error)
    return `Couldn’t be read just now${old ? `; these are from ${age}` : ''}.`
  if (usage.windows.length === 0) return 'Unknown: its provider names none.'
  return old ? `Read ${age}.` : null
}
