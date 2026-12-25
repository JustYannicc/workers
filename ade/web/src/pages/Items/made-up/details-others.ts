/** Those with an answer of their own; the others are made from their row. */
import type { Item } from '../types'
import {
  ago,
  ahead,
  aiko,
  crane,
  DAY,
  ferry,
  HOUR,
  haru,
  lantern,
  lena,
  long,
  mira,
  miraAtWork,
  noor,
  oskar,
  type Place,
  samir,
  tides,
  tobias,
  warehouse,
} from './basics.ts'
import { type Detail, lineOf, shortDetail } from './details.ts'
import { lateDetail } from './details-late.ts'
import { comment, event, reply, review, text, thread } from './talk.ts'

const pullId = (place: Place, key: number) =>
  `pull_request:${place.host}/${place.scope}#${key}`
const issueId = (place: Place, key: number) =>
  `issue:${place.host}/${place.scope}#${key}`

const more = new Map<string, (item: Item) => Partial<Detail>>([
  [pullId(ferry, 482), lateDetail],
  [
    pullId(ferry, 479),
    () => ({
      body: text(
        'First of three. Reads the winter plan beside the summer plan; nothing shows it yet.\n\n1. **This one:** read it\n2. #480 shows both in the week they change\n3. #481 drops the old reader',
      ),
      // Begun on the service and not sent: no second one can be given.
      unread: ['own_unsent_review'],
      milestone: { id: '1', title: 'Winter plan' },
      ties: [{ relation: 'blocked_by', id: pullId(ferry, 482) }],
    }),
  ],
  [
    pullId(tides, 118),
    (item) => ({
      body: text(
        '潮位をフィートではなくメートルで返します。\n\n- 計算は `level` の一か所だけ\n- 画面の表示は [lantern-ui#237](https://github.com/made-up-harbor/lantern-ui/pull/237) で変わります',
      ),
      talk: [
        ...shortDetail(item).talk,
        review(lena, 2 * HOUR, 'commented', 'Which other pages read this?'),
        thread(
          lena,
          2 * HOUR,
          lineOf(item, 'src/level.rs', '3.28084'),
          'Good riddance. Did anybody rely on feet?',
          { replies: [reply(haru, 90, 'いいえ、どこも使っていません。')] },
        ),
      ],
    }),
  ],
  [
    pullId(tides, 117),
    (item) => ({
      body: text(
        'Fourteen new stations. The table is **written by a machine**, so read `read.ts` and look only at the start of `table.ts`.\n\nTo write it again:\n\n```sh\npnpm stations --from measurements/ --to src/stations\n```',
      ),
      talk: [
        ...shortDetail(item).talk,
        thread(
          tobias,
          5 * HOUR,
          lineOf(item, 'src/stations/read.ts', "plan.step(0, 'winter')"),
          'Why is the first one read apart?',
        ),
      ],
      autoMerge: true,
    }),
  ],
  [
    pullId(lantern, 240),
    () => ({
      body: text(
        'Every icon now has the name it has in the drawings. 450 small files, all the same change; `src/icons/anchor` is enough to see it.',
      ),
    }),
  ],
  [
    pullId(crane, 73),
    (item) => ({
      body: text(
        'The crane stops at 14 metres a second, and gusts count.\n\n| Wind | Before | Now |\n|---|---:|---:|\n| steady | 20 | 14 |\n| gusts | not read | 14 |\n\nNeeds a look by somebody who has stood under it. Closes #67.',
      ),
      talk: [
        comment(oskar, 9 * HOUR, 'We had 17 on Tuesday, and the load swung.'),
        event(noor, 8 * HOUR, 'asked mholt for a review'),
        thread(
          oskar,
          7 * HOUR,
          lineOf(item, 'src/wind.rs', 'wind.max(gusts)'),
          'Should a single gust stop it?',
          {
            replies: [
              reply(noor, 6 * HOUR, 'Yes. A single gust is enough to hit us.'),
              reply(miraAtWork, 5 * HOUR, 'Then say for how long it stops.'),
            ],
          },
        ),
        ...shortDetail(item).talk,
      ],
      ties: [{ relation: 'closes', id: issueId(crane, 67) }],
      reviewers: [
        { who: miraAtWork, state: 'waiting' },
        { who: oskar, state: 'commented' },
      ],
    }),
  ],
  [
    pullId(ferry, 478),
    (item) => ({
      body: text(
        'Turning the page threw the seat plan away. It is kept now until the booking is done.',
      ),
      talk: [
        ...shortDetail(item).talk,
        event(mira, 2 * HOUR, 'deleted the branch'),
      ],
      branchGone: true,
      reviewers: [{ who: samir, state: 'approved' }],
      approvals: [{ needed: 1, by: [samir] }],
    }),
  ],
  [pullId(ferry, 468), () => ({ locked: true })],
  [pullId(lantern, 225), () => ({ archived: true })],
  [pullId(warehouse, 288), () => ({ unread: ['checks'] })],
  [
    pullId(ferry, 431),
    () => ({
      late: {
        since: ago(3 * HOUR),
        problem: {
          code: 'rate_limited',
          message: 'GitHub allows no more questions for now.',
          retry_at: ahead(24),
        },
      },
    }),
  ],
  [
    issueId(ferry, 465),
    (item) => ({
      body: text(
        '**What happens:** ferry 14 was 40 minutes late on Monday. Sixty people stood in the rain, because the page still said 18:00.\n\n**What should happen:** we know the delay an hour before. Tell them.\n\n### How to see it\n\n1. Book any evening ferry\n2. Let it be late\n3. Look at the page\n\n- [ ] Message on the phone\n- [ ] New time on the page',
      ),
      talk: [
        event(tobias, 8 * DAY, 'put it in Winter plan'),
        event(lena, 8 * DAY, 'assigned it to mira-holt'),
        ...shortDetail(item).talk,
        comment(mira, 15, '#482 does the message. The page comes after it.'),
      ],
      ties: [
        { relation: 'closed_by', id: pullId(ferry, 482) },
        { relation: 'child', id: issueId(ferry, 469) },
      ],
      milestone: { id: '1', title: 'Winter plan' },
    }),
  ],
  [
    issueId(ferry, 469),
    (item) => ({
      body: {
        ...text(
          `The list stands still for ${item.comments} seconds. ${'Here is what the phone wrote down while it did:\n\n    draw 214 rows, 31 ms each\n\n'.repeat(40)}`,
        ),
        cut: true,
      },
      ties: [{ relation: 'parent', id: issueId(ferry, 465) }],
      reviewers: [],
      talk: [
        ...shortDetail(item).talk,
        comment(long, 6 * HOUR, 'My phone is from 2017, if that helps.'),
        comment(aiko, 5 * HOUR, 'It does. I can see it on mine now.'),
      ],
    }),
  ],
  [
    issueId(crane, 67),
    () => ({ ties: [{ relation: 'closed_by', id: pullId(crane, 73) }] }),
  ],
])

export const makeDetail = (item: Item): Detail => ({
  ...shortDetail(item),
  ...more.get(item.id)?.(item),
})
