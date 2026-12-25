import { expect, type Page, test } from '@playwright/test'
import {
  atRest,
  frames,
  LIST,
  MAX_MOUNTED_ROWS,
  metrics,
  open,
  rowSelector,
  scrollTo,
} from './transcript-page'

/**
 * The line map beside the chat, and that every jump lands: the list holds the
 * line somebody reads, and must not take a jump for that line slipping away.
 * It works because a browser reports the scroll before it reports new sizes.
 */

/** Where a jump puts a message: this far under the top of the view. */
const LANDING = 24
const RAIL = '[aria-label^="Jump to message"]'

/** Somebody reads: the list holds a line 200ms after the last scroll. */
const readFor = async (page: Page) => {
  await atRest(page)
  await frames(page, 20)
}

/** How far a row starts under the top of the view. */
const under = (page: Page, key: string) =>
  page.evaluate(
    ([list, row]) => {
      const node = document.querySelector(row)
      const box = document.querySelector(list)?.getBoundingClientRect()
      return node && box ? node.getBoundingClientRect().top - box.top : null
    },
    [LIST, rowSelector(key)] as const,
  )

const expectLanded = async (page: Page, key: string) => {
  await atRest(page)
  const top = await under(page, key)
  expect(top, `${key} is not there`).not.toBeNull()
  expect(Math.abs((top ?? 0) - LANDING), `${key} at ${top}`).toBeLessThan(1.5)
  expect((await metrics(page)).tail).toBe('paused')
}

/** The message the view starts with, by its number. */
const turnInView = (page: Page) =>
  page.evaluate(() => {
    const top =
      document.querySelector('[data-message-list]')?.getBoundingClientRect()
        .top ?? 0
    const rows = [
      ...document.querySelectorAll<HTMLElement>(
        '.chat-message-stack > [data-message-row]',
      ),
    ]
    const row = rows.find((el) => el.getBoundingClientRect().bottom > top + 30)
    return Number(row?.dataset.messageRow?.match(/\d+/)?.[0])
  })

test('the arrows walk turn by turn while a line is being read', async ({
  page,
}) => {
  await open(page, 'turns=60')
  await scrollTo(page, (await metrics(page)).scrollHeight / 2)
  await readFor(page)
  await page.getByRole('button', { name: 'Next turn' }).click()
  await atRest(page)
  const from = await turnInView(page)
  await expectLanded(page, `user-${from}`)
  for (const turn of [from + 1, from + 2]) {
    await readFor(page)
    await page.getByRole('button', { name: 'Next turn' }).click()
    await expectLanded(page, `user-${turn}`)
  }
  for (const turn of [from + 1, from, from - 1]) {
    await readFor(page)
    await page.getByRole('button', { name: 'Previous turn' }).click()
    await expectLanded(page, `user-${turn}`)
  }
})

test('a click on the map lands near and far while a line is being read', async ({
  page,
}) => {
  await open(page, 'turns=375')
  const rail = page.locator(RAIL)
  const box = await rail.boundingBox()
  if (!box) throw new Error('no map')
  for (const part of [0.5, 0.51, 0.1, 0.9, 0.88]) {
    await readFor(page)
    await rail.click({ position: { x: 8, y: box.height * part } })
    // The pointer still names the message it jumped to.
    const label = await rail.getAttribute('aria-label')
    await expectLanded(page, `user-${label?.match(/\d+/)?.[0]}`)
  }
  expect((await metrics(page)).rows).toBeLessThan(MAX_MOUNTED_ROWS)
})

test('a jump from outside lands while a line is being read', async ({
  page,
}) => {
  await open(page, 'turns=60')
  await scrollTo(page, (await metrics(page)).scrollHeight / 2)
  const from = await turnInView(page)
  for (const turn of [from + 1, from - 1, from + 20, from]) {
    await readFor(page)
    const key = `user-${turn}`
    await page.evaluate((id) => window.__transcript?.focus(id), key)
    await atRest(page)
    const top = await under(page, key)
    const { height } = await page
      .locator(rowSelector(key))
      .evaluate((el) => el.getBoundingClientRect())
    const { clientHeight } = await metrics(page)
    expect(
      Math.abs((top ?? 0) + height / 2 - clientHeight / 2),
      `${key} at ${top}`,
    ).toBeLessThan(4)
  }
})

test('the turns in view are bright, and the wheel over the map scrolls', async ({
  page,
}) => {
  await open(page, 'turns=60')
  const lit = () =>
    page
      .locator('[data-minimap-strip]')
      .evaluateAll((strips) =>
        strips.flatMap((el, at) =>
          (el as HTMLElement).dataset.inView === 'true' ? [at] : [],
        ),
      )
  expect((await lit()).at(-1)).toBe(59)
  await page.locator(RAIL).hover()
  const { scrollTop } = await metrics(page)
  await page.mouse.wheel(0, -4000)
  await atRest(page)
  expect((await metrics(page)).scrollTop).toBeLessThan(scrollTop - 3000)
  expect((await lit()).at(-1)).toBeLessThan(59)
})
