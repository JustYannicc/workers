/** `#482`, the pull request with something of everything. */
import type { Check, Item } from '../types'
import {
  aiko,
  checker,
  DAY,
  ghost,
  HOUR,
  haru,
  lena,
  long,
  mira,
  samir,
  tobias,
} from './basics.ts'
import { checksOf, type Detail, lineOf } from './details.ts'
import { sha } from './row.ts'
import { comment, commit, event, reply, review, text, thread } from './talk.ts'

const PICTURE =
  'data:image/svg+xml,%3Csvg%20xmlns%3D%22http%3A%2F%2Fwww.w3.org%2F2000%2Fsvg%22%20width%3D%22360%22%20height%3D%2296%22%3E%3Crect%20width%3D%22360%22%20height%3D%2296%22%20rx%3D%2212%22%20fill%3D%22%2322577a%22%2F%3E%3Ctext%20x%3D%2220%22%20y%3D%2242%22%20font-size%3D%2218%22%20fill%3D%22%23fff%22%20font-family%3D%22sans-serif%22%3EFerry%2014%20is%2020%20minutes%20late%3C%2Ftext%3E%3Ctext%20x%3D%2220%22%20y%3D%2268%22%20font-size%3D%2213%22%20fill%3D%22%23cde%22%20font-family%3D%22sans-serif%22%3EIt%20now%20leaves%20at%2018%3A20%20from%20berth%203%3C%2Ftext%3E%3C%2Fsvg%3E'

const BODY = `Travellers find out about a delay when they stand on the pier. From now on everybody who booked gets a message **before** they leave home.

## What changes

| Delay | Before | Now |
|---|---|---|
| under 10 minutes | a red line on the page | nothing |
| from 10 minutes | a red line on the page | a message, once for each 10 minutes |
| no arrival known | "0 minutes late" | "It isn't known yet when it leaves" |

![The message on a phone](${PICTURE})

## How it works

\`minutesLate\` stays the only place that knows how late a ferry is. \`announce\` remembers what it told whom:

\`\`\`ts
const step = Math.floor(minutesLate(departure) / WORTH_TELLING)
if ((told.get(booking.id) ?? 0) >= step) continue
await send(booking.phone, describe(departure))
\`\`\`

> People forgive a late ferry. They don't forgive standing in the rain for it.
>
> — a traveller, in #465

## Still to do

- [x] Nobody is told twice about the same delay
- [x] A drifting ferry has no arrival
- [ ] Try it with the evening ferry
  - [ ] with 400 bookings
- [ ] Words in the other languages

The rules are written down in [docs/notices.md](docs/notices.md). Closes #465.

<details><summary>Numbers from last winter</summary>

1. 212 ferries were more than ten minutes late.
2. 9,480 people had booked one of them.

</details>`

const FILES = 'src/notices'

export function lateDetail(item: Item): Detail {
  const on = (
    file: string,
    words: string,
    more?: Parameters<typeof lineOf>[3],
  ) => lineOf(item, file, words, more)
  const counts = item.checks ?? { total: 0, passed: 0, failed: 0, running: 0 }
  const checks: Check[] = checksOf(item, counts).map((check, n) =>
    // Allowed to fail: it counts as passed.
    n === 0
      ? {
          ...check,
          name: 'tomorrow’s browser',
          state: 'failed',
          optional: true,
          required: false,
        }
      : check,
  )
  const [a, b, c] = ['1', '2', '3'].map((n) => sha(`${item.id} ${n}`))

  return {
    body: text(BODY, `https://${item.host}/${item.scope}/blob/main/`),
    older: [
      [
        commit(mira, 2 * DAY + 90, a, 'Ask how late a ferry is in one place'),
        commit(mira, 2 * DAY + 20, b, 'Send a message instead of a banner'),
        event(mira, 2 * DAY - 2, 'asked tobias-renn for a review'),
        comment(
          checker,
          2 * DAY - 5,
          'Preview: the page of this branch is at `late-notices.preview`.',
          { hidden: 'outdated' },
        ),
        ...Array.from({ length: 24 }, (_, n) =>
          comment(
            [lena, tobias, samir, mira][n % 4],
            2 * DAY - 30 - n * 20,
            [
              'What happens at night? Nobody wants a message at three.',
              'Only the ferries of the next two hours count, so nobody is woken.',
              'And when the ferry catches up again?',
              'Then nothing is sent. The page shows the new time.',
            ][n % 4],
          ),
        ),
      ],
      Array.from({ length: 16 }, (_, n) =>
        comment(
          [aiko, mira][n % 2],
          DAY + 10 * HOUR - n * 25,
          n % 2
            ? `Tried with ${(n + 1) * 25} bookings: ${n * 3 + 4} seconds.`
            : 'How long does it take with more bookings?',
        ),
      ),
    ],
    talk: [
      comment(
        lena,
        DAY + 2 * HOUR,
        'This is what people asked for at the counter **every day** last winter. Thank you!',
      ),
      comment(ghost, DAY + HOUR, 'Buy cheap ferry tickets here!!!', {
        hidden: 'spam',
      }),
      review(
        tobias,
        20 * HOUR,
        'changes_requested',
        'The idea is right. Two things have to change before it goes in: the message is sent one after the other, and a ferry that is early shows as late.',
      ),
      thread(
        tobias,
        20 * HOUR,
        on(`${FILES}/late.ts`, 'await send(booking.phone', {
          from: 'for (const booking of bookings)',
        }),
        'With 400 bookings the last one hears of it four minutes later. Can they go out side by side?',
        {
          replies: [
            reply(mira, 19 * HOUR, 'Yes. The sender takes 50 at once.'),
            reply(
              tobias,
              18 * HOUR,
              'Then something like this?\n\n```suggestion\n    await sendAll(bookings, describe(departure))\n```',
            ),
            reply(ghost, 17 * HOUR, 'first', { hidden: 'off-topic' }),
          ],
        },
      ),
      thread(
        tobias,
        20 * HOUR,
        on(`${FILES}/late.ts`, 'return Math.max(0'),
        'A ferry that leaves early was "-3 minutes late".',
        {
          resolved: true,
          replies: [reply(mira, 19 * HOUR, 'Never below zero now.')],
        },
      ),
      thread(
        haru,
        16 * HOUR,
        on(`${FILES}/old-banner.ts`, 'export function showBanner'),
        '他の場所でまだ使われていませんか？',
      ),
      thread(
        samir,
        15 * HOUR,
        {
          path: 'engine/src/delay.rs',
          new_line: 17,
          outdated: true,
          head_sha: b,
        },
        'This divides by zero when the ferry stands still.',
        {
          hidden: 'outdated',
          resolved: true,
          replies: [reply(mira, 14 * HOUR, 'There is `is_moving` now.')],
          more: 2,
        },
      ),
      commit(mira, 14 * HOUR, c, 'A drifting ferry has no arrival'),
      event(mira, 13 * HOUR, 'force-pushed to 7c1e0d2'),
      review(aiko, 9 * HOUR, 'approved', 'Reads well, and the test says why.'),
      review(samir, 8 * HOUR, 'dismissed'),
      thread(
        aiko,
        9 * HOUR,
        on('engine/src/delay.rs', 'position.knots > SLOWEST'),
        'Is half a knot enough with a strong current?',
      ),
      thread(
        mira,
        7 * HOUR,
        on('docs/notices.md', 'phone and page | ten minutes'),
        'Note to myself: say here that nothing is sent at night.',
      ),
      review(long, 5 * HOUR, 'commented', 'I only read the documentation.'),
      event(tobias, 3 * HOUR, 'put it in Winter plan'),
      commit(
        mira,
        25,
        item.branch?.head_sha ?? '',
        'Messages say one minute, not 1 minutes',
      ),
      comment(
        mira,
        4,
        'Ready for another look, @tobias-renn. What is left:\n\n- [x] never below zero\n- [ ] side by side',
      ),
    ],
    checks: [
      ...checks,
      {
        id: 'check:482-skipped',
        group: 'Release',
        name: 'put it online',
        state: 'skipped',
        name_of_state: 'not on this branch',
      },
    ],
    approvals: [
      { name: 'Everybody', needed: 2, by: [aiko] },
      { name: 'People of the engine', needed: 1, by: [] },
    ],
    reviewers: [
      { who: tobias, state: 'changes_requested' },
      { who: aiko, state: 'approved' },
      { who: long, state: 'commented' },
      { who: samir, state: 'waiting' },
      { who: haru, state: 'waiting' },
    ],
    ties: [
      { relation: 'closes', id: `issue:${item.host}/${item.scope}#465` },
      { relation: 'blocks', id: `pull_request:${item.host}/${item.scope}#479` },
      { relation: 'relates', id: `issue:${item.host}/${item.scope}#469` },
    ],
    unread: ['threads'],
    more: 3,
    milestone: { id: '1', title: 'Winter plan' },
  }
}
