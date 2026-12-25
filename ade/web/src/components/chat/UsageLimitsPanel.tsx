import { useDateTimeFormat } from '@iii-dev/console-ui/hooks'
import { Gauge, TrendingDown, TrendingUp, X } from '@iii-workers/icons'
import { type CSSProperties, Fragment } from 'react'
import { IconButton } from '@/components/ui/IconButton'
import type { OpenUsageLimits } from '@/hooks/use-usage-limits'
import {
  type AccountLimits,
  type LimitPace,
  type LimitWindowReading,
  PACE_WORDS,
  paceOf,
  readingNote,
  timeLeft,
  windowNote,
  windowSpoken,
} from '@/lib/account-limits'
import { level, percent, type TimeStyle } from '@/lib/claude-accounts-words'

const PACE_ICON: Record<LimitPace, typeof Gauge> = {
  ahead: TrendingUp,
  on: Gauge,
  under: TrendingDown,
}

const FILL = { normal: 'bg-ink', high: 'bg-warn', full: 'bg-alert' } as const

/** How much is used, and a line where even use would be: T3 Code's bar. */
function WindowBar({
  window,
  now,
}: {
  window: LimitWindowReading
  now: number
}) {
  const left = timeLeft(window, now)
  const even =
    left === null ? null : `clamp(3px, ${100 - left}%, calc(100% - 3px))`
  const places = {
    '--used': `${percent(window.usedPercent)}%`,
    '--even': even,
  } as CSSProperties
  return (
    <span aria-hidden className="relative h-6" style={places}>
      <span className="absolute inset-x-0 inset-y-2 rounded-full bg-border" />
      <span
        className={`absolute inset-y-2 left-0 w-(--used) rounded-full ${FILL[level(window)]}`}
      />
      {even ? (
        // In a gap of the bar, so that the line shows on any fill.
        <span className="absolute inset-y-1 left-(--even) w-0.5 -translate-x-1/2 rounded-full bg-ink-faint ring-2 ring-popover" />
      ) : null}
    </span>
  )
}

function Account({
  account,
  named,
  times,
}: {
  account: AccountLimits
  /** There are several: each says whose it is. */
  named: boolean
  times: TimeStyle
}) {
  const note = readingNote(account, times)
  return (
    <section
      data-usage-account={account.id}
      aria-label={account.name}
      className="flex min-w-0 flex-col gap-0.5"
    >
      {named ? (
        <h4 className="truncate text-xs text-ink-faint">
          {[account.name, account.plan].filter(Boolean).join(' · ')}
        </h4>
      ) : null}
      {account.usage && account.usage.windows.length > 0 ? (
        <div className="grid grid-cols-[minmax(0,11rem)_minmax(3rem,1fr)_auto] items-center gap-x-3 gap-y-0.5 text-xs">
          {account.usage.windows.map((window) => {
            const pace = paceOf(window, times.now)
            const Pace = pace ? PACE_ICON[pace] : null
            return (
              <Fragment key={window.label}>
                <span className="sr-only">{windowSpoken(window, times)}</span>
                <span aria-hidden className="flex min-w-0 items-center gap-2">
                  <span className="truncate text-ink-faint">
                    {window.label}
                  </span>
                  <span className="ml-auto shrink-0 font-medium text-ink tabular-nums">
                    {percent(window.usedPercent)}%
                  </span>
                </span>
                <WindowBar window={window} now={times.now} />
                <span
                  aria-hidden
                  className="flex items-center gap-2 whitespace-nowrap text-ink-faint tabular-nums"
                >
                  {Pace && pace ? (
                    <span title={PACE_WORDS[pace]} className="inline-flex">
                      <Pace className="size-3.5" />
                    </span>
                  ) : null}
                  <span className="ml-auto shrink-0">
                    {windowNote(window, times)}
                  </span>
                </span>
              </Fragment>
            )
          })}
        </div>
      ) : null}
      {note ? <p className="text-xs text-ink-faint">{note}</p> : null}
    </section>
  )
}

/**
 * What `/usage-limits` shows above the composer, after T3 Code's panel: per
 * window how much of the plan is used and when it is back. This chat's
 * account comes first; the others say where there is room.
 */
export function UsageLimitsPanel({
  limits,
  current,
  onClose,
}: {
  limits: OpenUsageLimits
  /** The account this chat runs on, where that is known. */
  current: string | null
  onClose: () => void
}) {
  useDateTimeFormat()
  const { family, now, reading } = limits
  const first = current ?? family.defaultAccount
  const accounts = [
    ...family.accounts.filter(({ id }) => id === first),
    ...family.accounts.filter(({ id }) => id !== first),
  ]
  const single = accounts.length === 1 ? accounts[0] : null
  return (
    <section
      data-usage-limits={family.id}
      aria-label="Usage limits"
      aria-busy={reading}
      className="mb-2 flex max-h-80 flex-col gap-2 overflow-y-auto rounded-lg border border-border bg-popover px-4 py-3 font-inter"
    >
      <header className="flex items-start gap-2.5">
        <Gauge aria-hidden className="mt-0.5 size-4 shrink-0 text-ink-faint" />
        <div className="min-w-0 flex-1">
          <h3 className="text-sm font-medium text-ink">Usage limits</h3>
          <p role="status" className="truncate text-xs text-ink-faint">
            {[
              family.name,
              single ? single.plan : `${accounts.length} accounts`,
              reading ? 'reading…' : null,
            ]
              .filter(Boolean)
              .join(' · ')}
          </p>
        </div>
        <IconButton label="Close usage limits" size="sm" onClick={onClose}>
          <X aria-hidden className="size-4" />
        </IconButton>
      </header>
      <div className="flex flex-col gap-2 pl-6.5">
        {accounts.map((account) => (
          <Account
            key={account.id}
            account={account}
            named={!single}
            times={{ now }}
          />
        ))}
      </div>
    </section>
  )
}
