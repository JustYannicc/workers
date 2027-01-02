import { expect, type Page, test } from '@playwright/test'
import {
  anchor,
  atRest,
  expectAtTail,
  frames,
  MAX_MOUNTED_ROWS,
  metrics,
  open,
  ROW,
  rowSelector,
  rowState,
  scrollTo,
} from './transcript-page'

/**
 * Which rows are in the page: few enough however long the chat gets, and never
 * without one the reader or the agent still needs.
 */

test('a short chat mounts every row and needs no spacer', async ({ page }) => {
  await open(page, 'turns=2')
  const { rows, spacers } = await metrics(page)
  expect(rows).toBeGreaterThan(0)
  expect(spacers).toBe(0)
})

test('a session left open stays bounded as rows arrive', async ({ page }) => {
  await open(page, 'turns=30')
  const before = await metrics(page)
  for (let round = 0; round < 40; round++) {
    await page.evaluate(() => window.__transcript?.append(5))
    await frames(page, 4)
  }
  await atRest(page)
  const after = await metrics(page)
  expect(after.rows).toBeLessThan(MAX_MOUNTED_ROWS)
  expect(after.nodes).toBeLessThan(before.nodes * 3)
  // Still on the tail: the reader never had to chase it.
  expect(after.tail).toBe('following')
  await expectAtTail(page)
  await expect(page.locator(rowSelector('reply-229'))).toBeInViewport()
})

test('batches that ran live leave the DOM once settled', async ({ page }) => {
  await open(page, 'turns=30')
  for (let round = 0; round < 12; round++) {
    const id = `live${round}`
    await page.evaluate((batch) => {
      window.__transcript?.startBatch(batch, 6)
    }, id)
    await expect(page.locator(rowSelector(`fc_${id}-0`))).toHaveCount(1)
    await page.evaluate((batch) => {
      window.__transcript?.settleBatch(batch)
      window.__transcript?.append(3)
    }, id)
    await frames(page, 4)
  }
  await atRest(page)
  expect((await metrics(page)).rows).toBeLessThan(MAX_MOUNTED_ROWS)
  await expect(page.locator(rowSelector('fc_live0-0'))).toHaveCount(0)
})

test('a page merging into the head batch keeps it mounted', async ({
  page,
}) => {
  await open(page, 'turns=60&more=1&headbatch=1')
  await scrollTo(page, 0)
  const head = await anchor(page)
  await page.evaluate(() => window.__transcript?.prependCalls('older', 3))
  await atRest(page)
  const after = await rowState(page, head.key)
  // The batch took a new first item but is the same row under the same key.
  expect(after?.marked).toBe(true)
})

test('a row the reader opened stays mounted and open', async ({ page }) => {
  await open(page, 'turns=100')
  const keys = await page.evaluate((row) => {
    const of = (selector: string) =>
      [...document.querySelectorAll<HTMLElement>(row)]
        .filter((el) => el.querySelector(selector))
        .map((el) => el.dataset.messageRow as string)
    return of('[data-function-call-group]')
  }, ROW)
  const collapsible = await page.evaluate((row) => {
    const found = [...document.querySelectorAll<HTMLElement>(row)].filter(
      (el) =>
        el.querySelector(
          '[data-function-call-group][data-can-collapse="true"]',
        ),
    )
    return found[found.length - 1]?.dataset.messageRow as string
  }, ROW)
  expect(collapsible).toBeTruthy()
  const untouched = keys.find((key) => key !== collapsible) as string
  const group = `${rowSelector(collapsible)} [data-function-call-group]`
  await page.locator(`${group} .chat-tool-group__head`).click()
  await expect(page.locator(group)).toHaveAttribute('data-expanded', 'true')
  await scrollTo(page, 0)
  // Proves the pin, not just the state: its untouched neighbor is gone.
  await expect(page.locator(rowSelector(untouched))).toHaveCount(0)
  await expect(page.locator(group)).toHaveAttribute('data-expanded', 'true')
})

test('a pending approval far above stays mounted and reachable', async ({
  page,
}) => {
  await open(page, 'turns=200')
  await page.evaluate(() => window.__transcript?.holdForApproval(2))
  await atRest(page)
  await expect(page.locator('[data-approval-actions]')).toHaveCount(1)
  await scrollTo(page, 1e9)
  await expect(page.locator('[data-approval-actions]')).toHaveCount(1)
  expect((await metrics(page)).rows).toBeLessThan(MAX_MOUNTED_ROWS)
  await scrollTo(page, Math.floor((await metrics(page)).scrollHeight / 2))
  await page.getByRole('button', { name: 'jump to action required' }).click()
  await atRest(page)
  await expect(page.locator('[data-approval-actions]')).toBeInViewport()
  // Its first enabled action, or the card itself when none is enabled.
  expect(
    await page.evaluate(
      () =>
        !!document.activeElement
          ?.closest('[data-message-id]')
          ?.querySelector('[data-approval-actions]'),
    ),
  ).toBe(true)
})

test('a selected row is held until the selection ends', async ({ page }) => {
  await open(page, 'turns=100')
  const key = 'progress-99'
  await expect(page.locator(rowSelector(key))).toHaveCount(1)
  await page.evaluate((selector) => {
    const node = document.querySelector(selector)
    if (node) getSelection()?.selectAllChildren(node)
  }, rowSelector(key))
  await atRest(page)
  await scrollTo(page, 0)
  await expect(page.locator(rowSelector(key))).toHaveCount(1)
  expect(await page.evaluate(() => getSelection()?.isCollapsed)).toBe(false)
  await page.evaluate(() => getSelection()?.removeAllRanges())
  await atRest(page)
  await expect(page.locator(rowSelector(key))).toHaveCount(0)
})

test('a batch keeps its tight spacing at the edge of the window', async ({
  page,
}) => {
  await open(page, 'turns=100')
  const groups = await page.evaluate((row) => {
    const stack = document.querySelector('.chat-message-stack')
    const rows = [...(stack?.querySelectorAll<HTMLElement>(row) ?? [])]
    return rows
      .filter((el) => el.querySelector(':scope > [data-function-call-group]'))
      .map((el, position) => ({
        position,
        // A row with no mounted neighbor above it is the case that matters.
        edge:
          el.previousElementSibling?.hasAttribute('data-transcript-spacer') ??
          false,
        margin: getComputedStyle(
          el.querySelector(':scope > [data-function-call-group]') as Element,
        ).marginTop,
      }))
  }, ROW)
  expect(groups.length).toBeGreaterThan(0)
  // Every batch in this transcript follows prose: all tight, edge or not.
  for (const group of groups) {
    expect(Number.parseFloat(group.margin)).toBeLessThan(0)
  }
})

/** Nothing in the chat has moved or grown for a quarter of a second. */
const expectStill = (page: Page) =>
  page.evaluate(
    () =>
      new Promise<void>((resolve) => {
        let last = ''
        let since = performance.now()
        const look = () => {
          const now = Array.from(
            document.querySelectorAll(
              '[data-message-list], .chat-tool-group__list',
            ),
            (list) => `${list.scrollTop}/${list.scrollHeight}`,
          ).join()
          if (now !== last) since = performance.now()
          last = now
          if (performance.now() - since > 250) resolve()
          else requestAnimationFrame(look)
        }
        look()
      }),
  )

/** A burst is on screen: its last reply is in view, and the tail stays put. */
const expectLanded = async (page: Page, turn: number) => {
  await expect(page.locator(rowSelector(`reply-${turn}`))).toBeInViewport()
  await expectAtTail(page)
  await expectStill(page)
  await expectAtTail(page)
}

/** Fraction of the viewport covered by rows, the worst frame while `run` goes.
 *  `asShown` looks at the end of each frame, at what it is about to show. The
 *  list still works on it in its animation frame and when heights change. */
const worstCoverage = async (
  page: Page,
  run: () => Promise<void>,
  asShown = false,
) => {
  const probe = { row: ROW, asShown }
  await page.evaluate(({ row, asShown }) => {
    const list = document.querySelector<HTMLElement>('[data-message-list]')
    if (!list) throw new Error('no list')
    const state = { min: 1, stop: false }
    ;(window as unknown as { __coverage: typeof state }).__coverage = state
    const look = () => {
      const box = list.getBoundingClientRect()
      let covered = 0
      for (const el of list.querySelectorAll(row)) {
        const rect = el.getBoundingClientRect()
        covered += Math.max(
          0,
          Math.min(rect.bottom, box.bottom) - Math.max(rect.top, box.top),
        )
      }
      state.min = Math.min(state.min, covered / box.height)
    }
    const tick = () => {
      if (state.stop) return
      const stack = asShown ? list.querySelector('.chat-message-stack') : null
      // A new observer reports once, after the ones that are there already. On
      // a row it would stay silent if that row leaves in this frame.
      if (stack) {
        new ResizeObserver((_, observer) => {
          observer.disconnect()
          look()
        }).observe(stack)
      } else look()
      requestAnimationFrame(tick)
    }
    requestAnimationFrame(tick)
  }, probe)
  await run()
  return page.evaluate(() => {
    const state = (
      window as unknown as { __coverage: { min: number; stop: boolean } }
    ).__coverage
    state.stop = true
    return state.min
  })
}

/** The most rows mounted at any moment while `run` goes, and how long the main
 *  thread worked. The time has the test's own polling and React's checks of a
 *  development build in it: compare several runs, not one. */
const costOf = async (page: Page, run: () => Promise<void>) => {
  const client = await page.context().newCDPSession(page)
  await client.send('Performance.enable')
  const worked = async () => {
    const { metrics: all } = await client.send('Performance.getMetrics')
    return (all.find((one) => one.name === 'TaskDuration')?.value ?? 0) * 1000
  }
  await page.evaluate((row) => {
    const stack = document.querySelector('.chat-message-stack')
    if (!stack) throw new Error('no stack')
    const state = { rows: 0, stop: () => rows.disconnect() }
    const look = () => {
      state.rows = Math.max(state.rows, document.querySelectorAll(row).length)
    }
    const rows = new MutationObserver(look)
    rows.observe(stack, { childList: true })
    look()
    ;(window as unknown as { __cost: typeof state }).__cost = state
  }, ROW)
  const before = await worked()
  await run()
  const work = Math.round((await worked()) - before)
  const rows = await page.evaluate(() => {
    const state = (
      window as unknown as { __cost: { rows: number; stop: () => void } }
    ).__cost
    state.stop()
    return state.rows
  })
  await client.detach()
  return { rows, work }
}

test('a burst and a fast scroll mount no more rows than the window allows', async ({
  page,
}) => {
  await open(page, 'turns=300')
  const burst = await costOf(page, async () => {
    await page.evaluate(() => window.__transcript?.append(15))
    await expectLanded(page, 314)
  })
  const from = (await metrics(page)).scrollTop
  await page.hover('[data-message-list]')
  const scroll = await costOf(page, async () => {
    for (let step = 0; step < 40; step++) await page.mouse.wheel(0, -900)
    await expectStill(page)
  })
  expect(from - (await metrics(page)).scrollTop).toBeGreaterThan(20_000)
  console.log(
    `burst: ${burst.rows} rows, ${burst.work} ms; ` +
      `fast scroll: ${scroll.rows} rows, ${scroll.work} ms`,
  )
  expect(burst.rows).toBeLessThan(MAX_MOUNTED_ROWS)
  expect(scroll.rows).toBeLessThan(MAX_MOUNTED_ROWS)
})

test('no frame of the glide after a burst is shown without its rows', async ({
  page,
}) => {
  await open(page, 'turns=60')
  const worst = await worstCoverage(
    page,
    async () => {
      await page.evaluate(() => window.__transcript?.append(15))
      await expectLanded(page, 74)
    },
    true,
  )
  expect(worst).toBeGreaterThan(0.5)
})

test('a burst of rows leaves no empty frame without motion either', async ({
  page,
}) => {
  await page.emulateMedia({ reducedMotion: 'reduce' })
  await open(page, 'turns=60')
  const worst = await worstCoverage(
    page,
    async () => {
      await page.evaluate(() => window.__transcript?.append(15))
      await expectLanded(page, 74)
    },
    true,
  )
  expect(worst).toBeGreaterThan(0.5)
})

test('a jump lands on its card while the list still scrolls', async ({
  page,
}) => {
  await open(page, 'turns=200')
  await page.evaluate(() => window.__transcript?.holdForApproval(40))
  await atRest(page)
  await scrollTo(page, Math.floor((await metrics(page)).scrollHeight / 2))
  await page.evaluate(
    () =>
      new Promise<void>((resolve) => {
        const list = document.querySelector('[data-message-list]')
        list?.addEventListener(
          'scroll',
          () =>
            setTimeout(() => {
              document
                .querySelector<HTMLElement>(
                  'button[aria-label="jump to action required"]',
                )
                ?.click()
              resolve()
            }),
          { once: true },
        )
        list?.scrollBy(0, 5)
      }),
  )
  await atRest(page)
  const off = await page.evaluate(() => {
    const middle = (el: Element | null | undefined) => {
      const rect = el?.getBoundingClientRect()
      return rect ? rect.top + rect.height / 2 : Number.NaN
    }
    return Math.abs(
      middle(
        document
          .querySelector('[data-approval-actions]')
          ?.closest('[data-message-id]'),
      ) - middle(document.querySelector('[data-message-list]')),
    )
  })
  expect(off).toBeLessThan(20)
})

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
    await atRest(page)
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
    await atRest(page)
    const inside = await at()
    expect(inside.top).toBeLessThan(before.top)
    expect(inside.tail).toBe(before.tail)
    // At its own top the chat takes over.
    for (let step = 0; step < 14; step++) await page.mouse.wheel(0, -200)
    await atRest(page)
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
    await atRest(page)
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
      await expect(rowOf(page, `one-${index}-0`)).toBeAttached()
      // Drawn too, so that the next one doesn't arrive in the same frame.
      await page.evaluate(
        () =>
          new Promise((resolve) =>
            requestAnimationFrame(() => requestAnimationFrame(resolve)),
          ),
      )
    }
    await atRest(page)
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
    await atRest(page)
    await expect(rowOf(page, 'long-5')).toHaveCount(0)
    await page.evaluate(() => window.__transcript?.focus('long-5'))
    await expect(rowOf(page, 'long-5')).toBeInViewport({ ratio: 0.9 })
    await expectStill(page)
    await expect(rowOf(page, 'long-5')).toBeInViewport({ ratio: 0.9 })
  })

  test('a call that waits stays in sight, and is found again', async ({
    page,
  }) => {
    await startLong(page)
    await page.evaluate(() => window.__transcript?.holdCall('long-3'))
    await atRest(page)
    const approve = page.locator(`${LONG} [data-message-action="approve"]`)
    await expect(approve).toBeInViewport()
    // Scrolled away by the person, in the list and then in the chat.
    await page.hover(LONG)
    for (let step = 0; step < 5; step++) await page.mouse.wheel(0, 200)
    await atRest(page)
    await expect(approve).not.toBeInViewport()
    await scrollTo(page, (await metrics(page)).scrollTop - 60)
    await page.getByRole('button', { name: 'jump to action required' }).click()
    await atRest(page)
    await expect(approve).toBeInViewport()
  })

  test('a list somebody reads in does not fold', async ({ page }) => {
    await startLong(page)
    await page.hover(LONG)
    await page.mouse.wheel(0, -100)
    await atRest(page)
    await page.evaluate(() => {
      window.__transcript?.settleBatch('long')
      window.__transcript?.stream('That covers those calls.')
    })
    await atRest(page)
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
      await atRest(page)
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
      await atRest(page)
      expect(await box(page, LONG)).toMatchObject({ height: 288 })
    })
  })
})
