import { expect, type Page, test } from '@playwright/test'
import {
  expectAtTail,
  metrics,
  open,
  rowSelector,
  scrollTo,
} from './transcript-page'

const settle = (page: Page) =>
  page.evaluate(
    () =>
      new Promise<void>((resolve) =>
        requestAnimationFrame(() =>
          requestAnimationFrame(() => setTimeout(resolve, 150)),
        ),
      ),
  )

test.describe('quiet tool rows', () => {
  const box = (page: Page, selector: string) =>
    page.evaluate((one) => {
      const element = document.querySelector<HTMLElement>(one)
      if (!element) return null
      const { backgroundColor, boxShadow } = getComputedStyle(element)
      return { height: element.offsetHeight, backgroundColor, boxShadow }
    }, selector)

  test('a call is one line without a card', async ({ page }) => {
    await open(page, 'turns=4')
    const none = { backgroundColor: 'rgba(0, 0, 0, 0)', boxShadow: 'none' }
    expect(await box(page, '.chat-tool-group')).toMatchObject(none)
    expect(await box(page, '.chat-tool-row')).toMatchObject(none)
    const heights = await page.evaluate(() =>
      Array.from(
        document.querySelectorAll<HTMLElement>('.chat-tool-row__head'),
        (head) => head.offsetHeight,
      ),
    )
    expect(new Set(heights)).toEqual(new Set([28]))
    // One alone has no line that counts it, several do.
    const heads = await page.evaluate(() =>
      Array.from(
        document.querySelectorAll<HTMLElement>('.chat-tool-group'),
        (group) => [
          group.dataset.functionCallCount === '1',
          (group.querySelector('.chat-tool-group__head') as HTMLElement)
            .offsetHeight === 0,
        ],
      ),
    )
    expect(new Set(heads.map(([alone]) => alone))).toEqual(
      new Set([true, false]),
    )
    for (const [alone, hidden] of heads) expect(hidden).toBe(alone)
  })

  test('a long list scrolls by itself, then hands the wheel to the chat', async ({
    page,
  }) => {
    await open(page, 'turns=6')
    await page.evaluate(() => window.__transcript?.startBatch('long', 30))
    await settle(page)
    const list = '.chat-tool-group[data-live="true"] .chat-tool-group__list'
    const at = () =>
      page.evaluate((one) => {
        const inner = document.querySelector(one) as HTMLElement
        const chat = document.querySelector(
          '[data-message-list]',
        ) as HTMLElement
        return {
          height: inner.clientHeight,
          left: Math.round(
            inner.scrollHeight - inner.clientHeight - inner.scrollTop,
          ),
          top: inner.scrollTop,
          tail: chat.dataset.tailScroll,
        }
      }, list)
    const before = await at()
    expect(before).toMatchObject({ height: 288, left: 0 })
    await page.hover(list)
    await page.mouse.wheel(0, -100)
    await settle(page)
    const inside = await at()
    expect(inside.top).toBeLessThan(before.top)
    expect(inside.tail).toBe(before.tail)
    // At its own top the chat takes over.
    for (let step = 0; step < 14; step++) await page.mouse.wheel(0, -200)
    await settle(page)
    expect((await at()).tail).toBe('paused')
  })

  const LONG = '.chat-tool-group[data-live="true"] .chat-tool-group__list'
  /** Thirty calls: a list that scrolls by itself. */
  const startLong = async (page: Page) => {
    await open(page, 'turns=6')
    await page.evaluate(() => {
      window.__transcript?.setWorking(true)
      window.__transcript?.startBatch('long', 30)
    })
    await settle(page)
  }
  const rowOf = (page: Page, id: string) =>
    page.locator(`[data-message-row="${id}"]`)

  test('calls that arrive one by one keep the list and the chat at their ends', async ({
    page,
  }) => {
    await open(page, 'turns=6')
    await page.evaluate(() => window.__transcript?.setWorking(true))
    for (let index = 0; index < 20; index++) {
      await page.evaluate(
        (one) => window.__transcript?.startBatch(`one-${one}`, 1),
        index,
      )
      await page.waitForTimeout(40)
    }
    await settle(page)
    await expect(rowOf(page, 'one-19-0')).toBeInViewport({ ratio: 0.9 })
    expect(await box(page, LONG)).toMatchObject({ height: 288 })
    await expectAtTail(page)
  })

  test('a call in a long folded batch is gone to', async ({ page }) => {
    await startLong(page)
    await page.evaluate(() => {
      window.__transcript?.settleBatch('long')
      window.__transcript?.stream('That covers those calls.')
      window.__transcript?.setWorking(false)
    })
    await settle(page)
    await expect(rowOf(page, 'long-5')).toHaveCount(0)
    await page.evaluate(() => window.__transcript?.focus('long-5'))
    await expect(rowOf(page, 'long-5')).toBeInViewport({ ratio: 0.9 })
    // It stays there once everything has come to rest.
    await settle(page)
    await expect(rowOf(page, 'long-5')).toBeInViewport({ ratio: 0.9 })
  })

  test('a call that waits stays in sight, and is found again', async ({
    page,
  }) => {
    await startLong(page)
    await page.evaluate(() => window.__transcript?.holdCall('long-3'))
    await settle(page)
    const approve = page.locator(`${LONG} [data-message-action="approve"]`)
    await expect(approve).toBeInViewport()
    // Scrolled away by the person, in the list and then in the chat.
    await page.hover(LONG)
    for (let step = 0; step < 5; step++) await page.mouse.wheel(0, 200)
    await settle(page)
    await expect(approve).not.toBeInViewport()
    await scrollTo(page, (await metrics(page)).scrollTop - 60)
    await page.getByRole('button', { name: 'waits for you: jump to it' }).click()
    await settle(page)
    await expect(approve).toBeInViewport()
  })

  test('a list somebody reads in does not fold', async ({ page }) => {
    await startLong(page)
    await page.hover(LONG)
    await page.mouse.wheel(0, -100)
    await settle(page)
    await page.evaluate(() => {
      window.__transcript?.settleBatch('long')
      window.__transcript?.stream('That covers those calls.')
    })
    await settle(page)
    await expect(
      page.locator(`${rowSelector('fc_long-0')} [data-function-call-group]`),
    ).toHaveAttribute('data-expanded', 'true')
  })

  for (const width of [1440, 400]) {
    test(`a long title leaves the reason of a failure its room at ${width}px`, async ({
      page,
    }) => {
      await page.setViewportSize({ width, height: 900 })
      await open(page, 'turns=2')
      await page.evaluate(() => {
        window.__transcript?.startBatch('bad', 1)
        window.__transcript?.failCall('bad-0', 'The disk is full')
      })
      await settle(page)
      const cut = await page
        .locator('[data-message-row="bad-0"] .chat-tool-row__subtitle > span')
        .evaluate((reason) => reason.scrollWidth > reason.clientWidth)
      expect(cut).toBe(false)
    })
  }

  test.describe('under a finger', () => {
    test.use({ hasTouch: true, isMobile: true })
    test('a line is as high as a finger needs', async ({ page }) => {
      await open(page, 'turns=4')
      expect(await box(page, '.chat-tool-row__head')).toMatchObject({
        height: 44,
      })
      await page.evaluate(() => window.__transcript?.startBatch('long', 30))
      await settle(page)
      expect(await box(page, LONG)).toMatchObject({ height: 288 })
    })
  })
})
