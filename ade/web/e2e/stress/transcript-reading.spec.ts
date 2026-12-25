import { expect, type Page, test } from '@playwright/test'
import {
  anchor,
  atRest,
  expectAtTail,
  expectMoved,
  frames,
  LIST,
  MAX_MOUNTED_ROWS,
  metrics,
  open,
  rowSelector,
  scrollTo,
  wheel,
} from './transcript-page'

/**
 * What a reader does in every chat: open it, watch an answer grow, leave the
 * end and come back, load older messages, jump to one. The one file that also
 * runs in WebKit, which moves the offset in its own ways.
 */

const SENTENCE = 'A streaming sentence of the reply. '
/** A burst of an answer, and a few frames of it being written out. */
const token = async (page: Page) => {
  await page.evaluate(
    (text) => window.__transcript?.stream(text),
    SENTENCE.repeat(8),
  )
  await frames(page, 6)
}
const latest = (page: Page) =>
  page.getByRole('button', { name: 'jump to latest message' })

test('a chat of 3,000 messages opens at its end', async ({ page }) => {
  await open(page, 'turns=400')
  const m = await metrics(page)
  expect(m.rows).toBeLessThan(MAX_MOUNTED_ROWS)
  expect(m.spacers).toBeGreaterThan(0)
  expect(m.fromTail).toBeLessThan(2)
  expect(m.tail).toBe('following')
  await expect(page.locator(rowSelector('reply-399'))).toBeInViewport()
})

test('a growing answer is followed to its end', async ({ page }) => {
  await open(page, 'turns=100')
  const { scrollHeight } = await metrics(page)
  for (let step = 0; step < 30; step++) {
    await token(page)
    const m = await metrics(page)
    expect(m.tail, `at token ${step}`).toBe('following')
    // The glide trails the growth a little; the newest lines stay in view.
    expect(m.fromTail, `at token ${step}`).toBeLessThan(m.clientHeight / 2)
  }
  await atRest(page)
  const m = await metrics(page)
  expect(m.scrollHeight).toBeGreaterThan(scrollHeight + m.clientHeight)
  expect(m.fromTail).toBeLessThan(2)
})

test('a follow that stops under a pixel still lands', async ({ page }) => {
  await open(page, 'turns=100')
  await page.evaluate(() => window.__transcript?.stream('A short token.'))
  await expectAtTail(page)
})

test('an answer growing below does not move a reader who scrolled up', async ({
  page,
}) => {
  await open(page, 'turns=100')
  await token(page)
  await wheel(page, -400)
  const before = await anchor(page)
  for (let step = 0; step < 10; step++) await token(page)
  await atRest(page)
  await expectMoved(page, before, 0, 2)
  expect((await metrics(page)).tail).toBe('paused')
})

test('"latest" during an answer lands on its end and follows on', async ({
  page,
}) => {
  await open(page, 'turns=100')
  await token(page)
  await wheel(page, -2000)
  expect((await metrics(page)).tail).toBe('paused')
  await token(page)
  await latest(page).click()
  for (let step = 0; step < 10; step++) await token(page)
  await atRest(page)
  const m = await metrics(page)
  expect(m.tail).toBe('following')
  expect(m.fromTail).toBeLessThan(2)
  await expect(latest(page)).toHaveCount(0)
})

test('"latest" after an answer lands on the last row from far away', async ({
  page,
}) => {
  await open(page, 'turns=200')
  await token(page)
  await page.evaluate(() => {
    window.__transcript?.finishStream()
    window.__transcript?.append(3)
  })
  await scrollTo(page, 3000)
  await latest(page).click()
  await atRest(page)
  const m = await metrics(page)
  expect(m.tail).toBe('following')
  expect(m.fromTail).toBeLessThan(2)
  await expect(page.locator(rowSelector('reply-203'))).toBeInViewport()
})

test('older messages landing on top keep the same rows in view', async ({
  page,
}) => {
  await open(page, 'turns=60&more=1')
  const { scrollHeight } = await metrics(page)
  await scrollTo(page, Math.floor(scrollHeight / 2))
  const before = await anchor(page)
  await page.evaluate(() => window.__transcript?.prepend(20))
  await atRest(page)
  const after = await expectMoved(page, before, 0, 2)
  // The same node: a prepend commit must not unmount the rows on screen.
  expect(after?.marked).toBe(true)
  expect((await metrics(page)).rows).toBeLessThan(MAX_MOUNTED_ROWS)
})

test('older messages landing near the top move nothing either', async ({
  page,
}) => {
  await open(page, 'turns=60&more=1')
  await scrollTo(page, 200)
  // The text, not its row: the first reply hands its agent's name to an older
  // one, so its row gets shorter at the top.
  const text = () =>
    page
      .locator(`${rowSelector('intro-0')} p`)
      .first()
      .evaluate((el) => el.getBoundingClientRect().top)
  // Right after a scroll: the page is asked for on the way up, and the list
  // holds no line yet.
  const [before, after] = await page.evaluate(
    async ([list, row]) => {
      const top = () =>
        document.querySelector(row)?.getBoundingClientRect().top ?? 0
      const frame = () => new Promise(requestAnimationFrame)
      document.querySelector(list)?.scrollBy(0, -20)
      await frame()
      await frame()
      const was = top()
      window.__transcript?.prepend(20)
      for (let i = 0; i < 6; i++) await frame()
      return [was, top()]
    },
    [LIST, `${rowSelector('intro-0')} p`] as const,
  )
  expect(Math.abs(after - before)).toBeLessThan(2)
  const rested = await text()
  await page.evaluate(() => window.__transcript?.prepend(20))
  await atRest(page)
  expect(Math.abs((await text()) - rested)).toBeLessThan(2)
})

test('older messages landing on a short chat are corrected once', async ({
  page,
}) => {
  await open(page, 'turns=2&more=1')
  expect((await metrics(page)).spacers).toBe(0)
  await scrollTo(page, 300)
  const before = await anchor(page)
  await page.evaluate(() => window.__transcript?.prepend(1))
  await atRest(page)
  await expectMoved(page, before, 0, 2)
})

test('a jump to a short row between tall ones lands in the middle', async ({
  page,
}) => {
  // Rows mounting between the viewport top and the target are in view, so no
  // correction covers them: they push it down unless the landing settles.
  await open(page, 'turns=200&uniform=46')
  await expect(page.locator(rowSelector('row-40'))).toHaveCount(0)
  await page.evaluate(() => window.__transcript?.focus('row-40'))
  await atRest(page)
  const list = await page.locator('[data-message-list]').boundingBox()
  const row = await page.locator(rowSelector('row-40')).boundingBox()
  if (!list || !row) throw new Error('row-40 is not drawn')
  const middle = (box: typeof list) => box.y + box.height / 2
  expect(Math.abs(middle(row) - middle(list))).toBeLessThan(100)
})
