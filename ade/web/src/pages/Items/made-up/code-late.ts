/** The code of `#482`, written by hand: every kind of change there is. */
import { type CodeFile, filled, written } from './code.ts'

const LATE_OLD = `import type { Departure } from '../timetable/departure'
import { showBanner } from './old-banner'

const MINUTE = 60_000

/** How late a ferry is, in whole minutes. */
export function minutesLate(departure: Departure): number {
  const { planned, expected } = departure
  if (!expected) return 0
  return Math.round((expected - planned) / MINUTE)
}

export function isLate(departure: Departure): boolean {
  return minutesLate(departure) > 5
}

export function describe(departure: Departure): string {
  const late = minutesLate(departure)
  return late === 0 ? 'On time' : late + ' minutes late'
}

export function sortByDelay(departures: Departure[]): Departure[] {
  return [...departures].sort((a, b) => minutesLate(b) - minutesLate(a))
}

export function announce(departure: Departure) {
  if (isLate(departure)) showBanner(describe(departure))
}
`

const LATE_NEW = `import type { Booking } from '../bookings/booking'
import type { Departure } from '../timetable/departure'
import { send } from './send'

const MINUTE = 60_000
/** Below this nobody changes their plans. */
const WORTH_TELLING = 10

/** How late a ferry is, in whole minutes. */
export function minutesLate(departure: Departure): number {
  const { planned, expected } = departure
  if (!expected) return 0
  return Math.max(0, Math.round((expected - planned) / MINUTE))
}

export function isLate(departure: Departure): boolean {
  return minutesLate(departure) >= WORTH_TELLING
}

export function describe(departure: Departure): string {
  const late = minutesLate(departure)
  if (late === 0) return 'On time'
  return late === 1 ? '1 minute late' : \`\${late} minutes late\`
}

export function sortByDelay(departures: Departure[]): Departure[] {
  return [...departures].sort((a, b) => minutesLate(b) - minutesLate(a))
}

/** Tells everybody who booked, once for each step of ten minutes. */
export async function announce(
  departure: Departure,
  bookings: Booking[],
  told: Map<string, number>,
) {
  const step = Math.floor(minutesLate(departure) / WORTH_TELLING)
  for (const booking of bookings) {
    if ((told.get(booking.id) ?? 0) >= step) continue
    await send(booking.phone, describe(departure))
    told.set(booking.id, step)
  }
}
`

const TEST_NEW = `import { expect, it, vi } from 'vitest'
import { announce, describe as words, isLate } from './late'
import { send } from './send'

vi.mock('./send')

const at = (planned: number, expected?: number) => ({ planned, expected })

it('says nothing about a few minutes', () => {
  expect(isLate(at(0, 9 * 60_000))).toBe(false)
  expect(isLate(at(0, 10 * 60_000))).toBe(true)
})

it('knows one minute from two', () => {
  expect(words(at(0, 60_000))).toBe('1 minute late')
  expect(words(at(0, 120_000))).toBe('2 minutes late')
})

it('tells nobody twice about the same delay', async () => {
  const told = new Map<string, number>()
  const bookings = [{ id: 'b1', phone: 'made up' }]
  await announce(at(0, 12 * 60_000), bookings, told)
  await announce(at(0, 14 * 60_000), bookings, told)
  expect(send).toHaveBeenCalledTimes(1)
})
`

const DELAY_OLD = `use std::time::Duration;

/// What the ferry reports about itself.
pub struct Position {
    pub miles_left: f64,
    pub knots: f64,
}

impl Position {
    /// When it arrives, from now.
    pub fn arrival(&self) -> Duration {
        let hours = self.miles_left / self.knots;
        Duration::from_secs_f64(hours * 3600.0)
    }
}

pub fn is_moving(position: &Position) -> bool {
    position.knots > 0.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn twelve_miles_at_twelve_knots_take_an_hour() {
        let position = Position { miles_left: 12.0, knots: 12.0 };
        assert_eq!(position.arrival(), Duration::from_secs(3600));
    }
}
`

const DELAY_NEW = `use std::time::Duration;

/// Slower than this it is drifting, not sailing.
const SLOWEST: f64 = 0.5;

/// What the ferry reports about itself.
#[derive(Debug, Clone, Copy)]
pub struct Position {
    pub miles_left: f64,
    pub knots: f64,
}

impl Position {
    /// When it arrives, from now. \`None\` while it doesn't move.
    pub fn arrival(&self) -> Option<Duration> {
        if !is_moving(self) {
            return None;
        }
        let hours = self.miles_left / self.knots;
        Some(Duration::from_secs_f64(hours * 3600.0))
    }
}

pub fn is_moving(position: &Position) -> bool {
    position.knots > SLOWEST
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn twelve_miles_at_twelve_knots_take_an_hour() {
        let position = Position { miles_left: 12.0, knots: 12.0 };
        assert_eq!(position.arrival(), Some(Duration::from_secs(3600)));
    }

    #[test]
    fn a_drifting_ferry_has_no_arrival() {
        let position = Position { miles_left: 12.0, knots: 0.0 };
        assert_eq!(position.arrival(), None);
    }
}
`

const CSS_OLD = `.departure {
  display: grid;
  grid-template-columns: 5rem 1fr auto;
  gap: 0.5rem;
}

.departure .late {
  color: red;
}

.banner {
  position: fixed;
  top: 0;
}
`
const CSS_NEW = `.departure {
  display: grid;
  grid-template-columns: 5rem 1fr auto;
  gap: 0.75rem;
}

.departure .late {
  color: var(--color-warning);
  font-variant-numeric: tabular-nums;
}

@container (width < 24rem) {
  .departure {
    grid-template-columns: 4rem 1fr;
  }
}
`

const DOCS_OLD = `# Notices

A notice is shown on the page.

| Kind | Where |
|---|---|
| Late | on the page |
| Cancelled | on the page |

## Try it

Run \`pnpm notices\`.
`
const DOCS_NEW = `# Notices

A notice goes to the phone of everybody who booked. The page shows it too.

| Kind | Where | From |
|---|---|---|
| Late | phone and page | ten minutes |
| Cancelled | phone and page | at once |

> A ferry that drifts has no arrival. Then the notice says so.

## Try it

Run \`pnpm notices --dry-run\`. Nothing is sent.
`

const PACKAGE_OLD = `{
  "name": "ferry",
  "private": true,
  "scripts": {
    "notices": "node src/notices/run.ts"
  },
  "dependencies": {
    "harbor-dates": "5.1.0"
  }
}`
const PACKAGE_NEW = `{
  "name": "ferry",
  "private": true,
  "scripts": {
    "notices": "node src/notices/run.ts",
    "notices:watch": "node --watch src/notices/run.ts"
  },
  "dependencies": {
    "harbor-dates": "5.1.0",
    "harbor-messages": "2.0.3"
  }
}
`

const BANNER_OLD = `let banner: HTMLElement | undefined

export function showBanner(text: string) {
  banner ??= document.body.appendChild(document.createElement('div'))
  banner.className = 'banner'
  banner.textContent = text
}
`

const CLOCK = `export const now = () => Date.now()

export const inMinutes = (minutes: number) => now() + minutes * 60_000
`

const STEPS_OLD = `import { now } from '../lib/clock'

export const steps = [10, 20, 30]

export function next(minutes: number) {
  return steps.find((step) => step > minutes)
}

export const checkedAt = now()
`
const STEPS_NEW = STEPS_OLD.replace('../lib/clock', '../time/clock').replace(
  '[10, 20, 30]',
  '[10, 20, 30, 45, 60]',
)

export const lateFiles: CodeFile[] = [
  filled('data/ports.json', 1_460, 1_180),
  written({ path: 'docs/notices.md', old: DOCS_OLD, new: DOCS_NEW }),
  {
    path: 'docs/pictures/late-notice.png',
    picture: 'added',
    additions: 0,
    deletions: 0,
  },
  written({ path: 'engine/src/delay.rs', old: DELAY_OLD, new: DELAY_NEW }),
  written({
    path: 'package.json',
    old: PACKAGE_OLD,
    new: PACKAGE_NEW,
    viewed: true,
  }),
  written({
    path: 'src/notices/late.css',
    old: CSS_OLD,
    new: CSS_NEW,
    changed_since: true,
  }),
  written({ path: 'src/notices/late.test.ts', new: TEST_NEW }),
  written({ path: 'src/notices/late.ts', old: LATE_OLD, new: LATE_NEW }),
  written({
    path: 'src/notices/old-banner.ts',
    old: BANNER_OLD,
    viewed: true,
  }),
  written({
    path: 'src/notices/steps.ts',
    was: 'src/notices/levels.ts',
    old: STEPS_OLD,
    new: STEPS_NEW,
  }),
  written({
    path: 'src/time/clock.ts',
    was: 'src/lib/clock.ts',
    old: CLOCK,
    new: CLOCK,
  }),
]
