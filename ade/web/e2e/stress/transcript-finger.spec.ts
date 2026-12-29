import { expect, type Page, test } from '@playwright/test'
import { metrics, open, ROW, rowState, scrollTo } from './transcript-page'

const settle = (page: Page) =>
  page.evaluate(
    () =>
      new Promise<void>((resolve) =>
        requestAnimationFrame(() =>
          requestAnimationFrame(() => setTimeout(resolve, 150)),
        ),
      ),
  )

/** The list's library waits with its corrections on an iPhone, and nowhere else. */
const IPHONE =
  'Mozilla/5.0 (iPhone; CPU iPhone OS 18_6 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.6 Mobile/15E148 Safari/604.1'

test.describe('a finger on the transcript, on an iPhone', () => {
  test.use({ userAgent: IPHONE })

  const touch = (page: Page, type: 'touchstart' | 'touchend') =>
    page.evaluate((kind) => {
      const target = document.querySelector<HTMLElement>('[data-message-list]')
      if (!target) throw new Error('no list')
      const finger = new Touch({ identifier: 1, target, clientY: 400 })
      target.dispatchEvent(
        new TouchEvent(kind, {
          bubbles: true,
          touches: kind === 'touchstart' ? [finger] : [],
          changedTouches: [finger],
        }),
      )
    }, type)

  /** Puts a finger down and pulls the list, so that the finger owns the scroll. */
  const pull = async (page: Page, by: number) => {
    await touch(page, 'touchstart')
    for (let step = 0; step < 5; step++) {
      await page.evaluate((y) => {
        const list = document.querySelector<HTMLElement>('[data-message-list]')
        if (list) list.scrollTop -= y
      }, by / 5)
      await page.waitForTimeout(30)
    }
  }

  /** Changes the height of the last row that is above the view. */
  const growAbove = async (page: Page, by: number) => {
    await page.evaluate(
      ({ px, row }) => {
        const top =
          document.querySelector('[data-message-list]')?.getBoundingClientRect()
            .top ?? 0
        const above = [...document.querySelectorAll<HTMLElement>(row)]
          .filter((el) => el.getBoundingClientRect().bottom <= top)
          .at(-1)
        if (!above) throw new Error('no row above the view')
        const now = Number.parseFloat(above.style.paddingBottom) || 0
        above.style.paddingBottom = `${now + px}px`
      },
      { px: by, row: ROW },
    )
    await settle(page)
  }

  /** The first row whose top is in view: something above it can grow. */
  const readRow = (page: Page) =>
    page.evaluate((row) => {
      const top =
        document.querySelector('[data-message-list]')?.getBoundingClientRect()
          .top ?? 0
      const node = [...document.querySelectorAll<HTMLElement>(row)]
        .slice(1)
        .find((el) => el.getBoundingClientRect().top > top + 20)
      return {
        key: node?.dataset.messageRow ?? '',
        top: node?.getBoundingClientRect().top ?? Number.NaN,
      }
    }, ROW)

  // Twenty rows and fewer are all mounted: nothing stands above the first one.
  for (const [chat, turns] of [
    ['long', 60],
    ['short', 5],
  ] as const) {
    test(`a row above that changes moves nothing in a ${chat} chat`, async ({
      page,
    }) => {
      await open(page, `turns=${turns}`)
      const m = await metrics(page)
      await scrollTo(page, Math.floor((m.scrollHeight - m.clientHeight) / 2))
      await pull(page, 60)
      const read = await readRow(page)
      const moved = async () =>
        Math.abs(((await rowState(page, read.key))?.top ?? 1e9) - read.top)
      for (const by of [254, -5, -200, 300]) {
        await growAbove(page, by)
        expect(await moved(), `after ${by}`).toBeLessThan(2)
      }
      await touch(page, 'touchend')
      expect(await moved()).toBeLessThan(2)
      // The scroll counts as over once nothing moved for a moment.
      await page.waitForTimeout(500)
      expect(await moved(), 'once the finger is up').toBeLessThan(2)
    })
  }

  test('two rows above that change at once move nothing', async ({ page }) => {
    await open(page, 'turns=60')
    const m = await metrics(page)
    await scrollTo(page, Math.floor((m.scrollHeight - m.clientHeight) / 2))
    await pull(page, 60)
    const read = await readRow(page)
    // The upper one pushes the lower one's edge into the view, before that one
    // is looked at.
    await page.evaluate((row) => {
      const top =
        document.querySelector('[data-message-list]')?.getBoundingClientRect()
          .top ?? 0
      const above = [...document.querySelectorAll<HTMLElement>(row)].filter(
        (el) => el.getBoundingClientRect().bottom <= top,
      )
      if (above.length < 2) throw new Error('no two rows above the view')
      for (const el of above.slice(-2)) el.style.paddingBottom = '300px'
    }, ROW)
    await settle(page)
    const top = async () => (await rowState(page, read.key))?.top ?? 1e9
    expect(Math.abs((await top()) - read.top)).toBeLessThan(2)
    await touch(page, 'touchend')
    await page.waitForTimeout(500)
    expect(Math.abs((await top()) - read.top)).toBeLessThan(2)
  })

  test('an older page that lands under the finger moves nothing', async ({
    page,
  }) => {
    await open(page, 'turns=60&more=1')
    const m = await metrics(page)
    await scrollTo(page, Math.floor((m.scrollHeight - m.clientHeight) / 2))
    await pull(page, 60)
    const { key } = await readRow(page)
    await growAbove(page, 254)
    const { top } = (await rowState(page, key)) ?? { top: Number.NaN }
    await page.evaluate(() => window.__transcript?.prepend(20))
    await settle(page)
    const under = await rowState(page, key)
    expect(Math.abs((under?.top ?? 1e9) - top)).toBeLessThan(2)
    await touch(page, 'touchend')
    await page.waitForTimeout(500)
    const after = await rowState(page, key)
    expect(Math.abs((after?.top ?? 1e9) - top)).toBeLessThan(2)
  })
})
