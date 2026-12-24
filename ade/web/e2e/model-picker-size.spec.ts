/// <reference lib="dom" />

import { fileURLToPath, URL } from 'node:url'
import { expect, type Page, test } from '@playwright/test'
import tailwindcss from '@tailwindcss/vite'
import react from '@vitejs/plugin-react'
import { build, type Rollup } from 'vite'

// The real picker in a real browser, no engine: only a browser lays it out,
// and the picker's box must not move or resize while someone uses it.
const ADE = 'http://ade.test'
const web = (path: string) =>
  fileURLToPath(new URL(`../${path}`, import.meta.url))

// One build for the file: the tests share a worker.
test.describe.configure({ mode: 'default' })
test.use({
  channel: process.env.CONSOLE_E2E_BROWSER_CHANNEL,
  video: 'off',
  actionTimeout: 5_000,
})

const files = new Map<string, string | Uint8Array>()

test.beforeAll(async () => {
  test.setTimeout(240_000)
  const result = (await build({
    configFile: false,
    root: web('.'),
    base: './',
    publicDir: false,
    logLevel: 'error',
    plugins: [react(), tailwindcss()],
    resolve: { alias: { '@': web('src') }, dedupe: ['react', 'react-dom'] },
    build: {
      write: false,
      minify: false,
      rollupOptions: { input: web('e2e/model-picker-size.fixture.tsx') },
    },
  })) as Rollup.RollupOutput
  let head = ''
  for (const file of result.output) {
    files.set(
      `/${file.fileName}`,
      file.type === 'chunk' ? file.code : file.source,
    )
    if (file.type === 'chunk' && file.isEntry) {
      head += `<script type="module" src="./${file.fileName}"></script>`
    } else if (file.fileName.endsWith('.css')) {
      head += `<link rel="stylesheet" href="./${file.fileName}">`
    }
  }
  files.set(
    '/',
    `<!doctype html><html data-theme="dark"><head><meta name="viewport" content="width=device-width,initial-scale=1">${head}</head><body class="bg-bg text-ink font-sans"><div id="root"></div></body></html>`,
  )
})

const TYPES: Record<string, string> = {
  js: 'text/javascript',
  css: 'text/css',
  svg: 'image/svg+xml',
}

async function openPage(page: Page, query: string) {
  page.on('pageerror', (error) => {
    throw error
  })
  await page.emulateMedia({ reducedMotion: 'reduce' })
  await page.route('**/*', async (route) => {
    const url = new URL(route.request().url())
    const body = url.origin === ADE ? files.get(url.pathname) : undefined
    if (body === undefined) return route.fulfill({ status: 404 })
    return route.fulfill({
      contentType: TYPES[url.pathname.split('.').pop() ?? ''] ?? 'text/html',
      body: typeof body === 'string' ? body : Buffer.from(body),
    })
  })
  await page.goto(`${ADE}/${query}`)
}

async function openPicker(page: Page, query = '') {
  await openPage(page, query)
  await page.locator('button[aria-label^="model"]').click()
  await expect(page.getByLabel('filter models')).toBeVisible()
}

const DESKTOP_BOX = '[data-slot="dropdown-menu-content"]'
const PHONE_BOX = '[role="dialog"]'

/** Where the box is once every animation in the page has ended. */
async function boxOf(page: Page, selector: string) {
  await page.evaluate(async () => {
    const frame = () => new Promise((done) => requestAnimationFrame(done))
    await frame()
    await frame()
    await Promise.all(
      document.getAnimations().map((animation) =>
        // An endless one (a spinner) never finishes and moves no box.
        animation.effect?.getComputedTiming().iterations === Infinity
          ? undefined
          : animation.finished.catch(() => undefined),
      ),
    )
  })
  const box = await page.locator(selector).boundingBox({ timeout: 5_000 })
  if (!box) throw new Error('the picker is not open')
  return box
}

/** Each step of a walk through the picker leaves the box where it was. */
async function walk(
  page: Page,
  selector: string,
  steps: Array<[string, () => Promise<unknown>]>,
) {
  const first = await boxOf(page, selector)
  const seen: Record<string, unknown> = {}
  const expected: Record<string, unknown> = {}
  for (const [name, step] of steps) {
    await step()
    seen[name] = await boxOf(page, selector)
    expected[name] = first
  }
  expect(seen).toEqual(expected)
}

/** The search and the footer stay where they are too, not just the box. */
const FRAME = ['[aria-label="filter models"]', '[aria-label="Add a provider"]']

async function frameOf(page: Page) {
  const tops: number[] = []
  for (const part of FRAME) {
    const box = await page.locator(part).boundingBox({ timeout: 5_000 })
    if (!box) throw new Error(`${part} is not shown`)
    tops.push(box.y)
  }
  return tops
}

const search = (page: Page, text: string) => () =>
  page.getByLabel('filter models').fill(text)
/** A tab of the rail: `:favorites` or a harness. */
const tab = (page: Page, id: string) => () =>
  page.locator(`[data-rail-tab="${id}"]`).click()
const back = (page: Page) => () =>
  page.getByRole('button', { name: /^back to models$/i }).click()

for (const [name, size, query] of [
  ['above the trigger', { width: 1280, height: 900 }, ''],
  ['below the trigger', { width: 1280, height: 900 }, '?at=top'],
  ['in a short window', { width: 1280, height: 520 }, ''],
] as const) {
  test(`the picker keeps its box on every page: ${name}`, async ({ page }) => {
    await page.setViewportSize(size)
    await openPicker(page, query)
    await walk(page, DESKTOP_BOX, [
      ["the chat's harness", tab(page, 'iii')],
      ['another harness', tab(page, 'acp-codex')],
      ['its older models', () => page.getByText('Older models').click()],
      ['a harness that is signed out', tab(page, 'acp-grok')],
      ['the favorites', tab(page, ':favorites')],
      ['a search with many matches', search(page, 'model')],
      ['a search with one match', search(page, 'cobalt model 3')],
      ['a search with none', search(page, 'nothing here')],
      ['the search cleared', search(page, '')],
      [
        'add a provider',
        () => page.getByRole('button', { name: 'Add a provider' }).click(),
      ],
      ['back from it', back(page)],
      [
        "a provider's settings",
        async () => {
          await tab(page, 'iii')()
          await page
            .locator('[data-provider-group="cobalt"]')
            .getByRole('button', { name: 'Configure' })
            .click()
        },
      ],
      ['back from them', back(page)],
    ])
  })
}

test('a tab scrolls its list, not the picker', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 })
  await openPicker(page)
  await boxOf(page, DESKTOP_BOX)
  const first = await frameOf(page)
  await tab(page, 'iii')()
  await boxOf(page, DESKTOP_BOX)
  expect(await frameOf(page)).toEqual(first)
  // The arrows walk the whole list, up from the first row to the last one.
  await page.getByLabel('filter models').press('ArrowUp')
  await boxOf(page, DESKTOP_BOX)
  expect(await frameOf(page)).toEqual(first)
  await expect(
    page.locator('[data-model-row="list/iii/cobalt::model-3"]'),
  ).toBeInViewport({ ratio: 1 })
})

test('a harness, its model and the effort by keyboard alone', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 900 })
  await openPage(page, '?stars=none')
  const trigger = page.locator('button[aria-label^="model"]')
  await trigger.focus()
  await page.keyboard.press('Enter')
  await expect(page.getByLabel('filter models')).toBeFocused()
  const box = await boxOf(page, DESKTOP_BOX)
  await page.keyboard.press('ArrowLeft')
  await expect(page.locator('[data-rail-tab="iii"]')).toBeFocused()
  await page.keyboard.press('ArrowDown')
  await expect(page.locator('[data-rail-tab="acp-codex"]')).toBeFocused()
  await expect(
    page.locator('[data-model-row="list/acp-codex/nova::model-3"]'),
  ).toBeVisible()
  await page.keyboard.press('ArrowRight')
  await page.keyboard.press('ArrowDown')
  await page.keyboard.press('ArrowDown')
  await page.keyboard.press('Enter')
  // The model is the chat's now, and the next choice is its effort.
  await expect(page.locator('[data-effort-level="default"]')).toBeFocused()
  await page.keyboard.press('End')
  await expect(page.locator('[data-effort-level="xhigh"]')).toBeFocused()
  expect(await boxOf(page, DESKTOP_BOX)).toEqual(box)
  await page.keyboard.press('Enter')
  await expect(page.locator(DESKTOP_BOX)).toHaveCount(0)
  await expect(trigger).toBeFocused()
  await expect(trigger).toHaveAttribute('aria-description', 'Harness: Codex')
  await expect(trigger).toHaveAttribute(
    'aria-label',
    /Nova model 3.*reasoning effort: xhigh/i,
  )
})

test('⌘2 picks the second row, and a typo still finds its model', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 900 })
  await openPicker(page, '?stars=none')
  const trigger = page.locator('button[aria-label^="model"]')
  await page.keyboard.press('ControlOrMeta+2')
  await expect(trigger).toHaveAttribute('aria-label', /Acme model 2/i)
  await search(page, 'cobalr 3')()
  await expect(page.locator('[data-model-row]')).toHaveCount(1)
  await page.getByLabel('filter models').press('Enter')
  // Its effort is fixed: nothing is left to choose.
  await expect(page.locator(DESKTOP_BOX)).toHaveCount(0)
  await expect(trigger).toHaveAttribute('aria-label', /Cobalt model 3/i)
})

/** Every model row on screen: which, where, and nothing else. */
const rowsOf = (page: Page) =>
  page.locator('[data-model-row]').evaluateAll((rows) =>
    rows.map((row) => {
      const { x, y, height } = row.getBoundingClientRect()
      return [row.getAttribute('data-model-row'), x, y, height]
    }),
  )

// A star changes no row's place, or the next click hits another model's star.
for (const [name, viewport, query, row] of [
  ['the first one', 'desktop', '?stars=none', 'list/iii/acme::model-2'],
  ['far down the list', 'desktop', '?stars=none', 'list/iii/cobalt::model-2'],
  ['the current model', 'desktop', '?stars=2,3,4', 'list/iii/acme::model-1'],
  ['a favorite', 'desktop', '?stars=1,2,3', 'favorite/iii/acme::model-2'],
  ['the only favorite', 'desktop', '?stars=1', 'favorite/iii/acme::model-1'],
  [
    'in a list that cannot scroll',
    'desktop',
    '?stars=none&models=4',
    'list/iii/acme::model-2',
  ],
  ["a harness's row", 'phone', '?stars=2,3,4', 'list/iii/acme::model-2'],
  ['the only favorite', 'phone', '?stars=2', 'favorite/iii/acme::model-2'],
  [
    'in a list that cannot scroll',
    'phone',
    '?stars=none&models=4',
    'list/iii/acme::model-2',
  ],
] as const) {
  test(`starring moves no row: ${name}, ${viewport}`, async ({ page }) => {
    await page.setViewportSize(
      viewport === 'phone'
        ? { width: 390, height: 844 }
        : { width: 1280, height: 900 },
    )
    await openPicker(page, query)
    if (row.startsWith('list/')) await tab(page, 'iii')()
    const picked = page.locator(`[data-model-row="${row}"]`)
    // Across the row to its star, as a hand does.
    await picked.scrollIntoViewIfNeeded()
    await picked.hover()
    const star = picked.locator('xpath=..').locator('[data-model-star]')
    const other = { on: 'off', off: 'on' }
    let state = (await star.getAttribute('data-model-star')) as 'on' | 'off'
    await boxOf(page, viewport === 'phone' ? PHONE_BOX : DESKTOP_BOX)
    const before = await rowsOf(page)
    const flip = async (press: () => Promise<unknown>) => {
      await press()
      state = other[state] as 'on' | 'off'
      await expect(star).toHaveAttribute('data-model-star', state)
      await boxOf(page, viewport === 'phone' ? PHONE_BOX : DESKTOP_BOX)
      expect(await rowsOf(page)).toEqual(before)
    }
    await flip(() => star.click())
    // The keyboard is on the star now, and both keys work on it.
    await flip(() => page.keyboard.press('Enter'))
    await expect(star).toBeFocused()
    await flip(() => page.keyboard.press('Space'))
    await flip(() => star.click())
  })
}

test('the favorites are up to date when the picker opens again', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 900 })
  await openPicker(page, '?stars=1,2,3')
  const favorites = () =>
    page
      .locator('[data-model-tab=":favorites"] [data-model-row]')
      .evaluateAll((rows) => rows.map((r) => r.getAttribute('data-model-row')))
  const star = (row: string) =>
    page
      .locator(`[data-model-row="${row}"]`)
      .locator('xpath=..')
      .locator('[data-model-star]')
  await tab(page, 'acp-codex')()
  await star('list/acp-codex/nova::model-3').click()
  await tab(page, ':favorites')()
  await star('favorite/iii/acme::model-2').click()
  // Off and on again keeps the place it had.
  await star('favorite/iii/acme::model-1').click()
  await star('favorite/iii/acme::model-1').click()
  await page.keyboard.press('Escape')
  await expect(page.locator(DESKTOP_BOX)).toHaveCount(0)
  await page.locator('button[aria-label^="model"]').click()
  await expect(page.getByLabel('filter models')).toBeVisible()
  await expect
    .poll(favorites)
    .toEqual([
      'favorite/iii/acme::model-1',
      'favorite/iii/acme::model-3',
      'favorite/acp-codex/nova::model-3',
    ])
})

test('a picker opened again while it closes has the new favorites', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 900 })
  await openPicker(page, '?stars=1,2')
  await page.emulateMedia({ reducedMotion: 'no-preference' })
  const favorite = page.locator('[data-model-row="favorite/iii/acme::model-2"]')
  await favorite.locator('xpath=..').locator('[data-model-star]').click()
  // Both in one task: the menu has no time to go.
  await page.evaluate(() => {
    const trigger = document.querySelector<HTMLElement>(
      'button[aria-label^="model"]',
    )
    document.activeElement?.dispatchEvent(
      new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }),
    )
    return new Promise<void>((done) =>
      requestAnimationFrame(() => {
        trigger?.click()
        done()
      }),
    )
  })
  await expect(page.locator(DESKTOP_BOX)).toBeVisible()
  await expect(
    page.locator('[data-model-row="favorite/iii/acme::model-1"]'),
  ).toBeVisible()
  await expect(favorite).toHaveCount(0)
})

// Five cards in a row, then three: both times the favorites start a new one.
for (const width of [1280, 780]) {
  test(`starring moves nothing in Manage models at ${width}px`, async ({
    page,
  }) => {
    await page.setViewportSize({ width, height: 900 })
    await openPicker(page, '?stars=none')
    await page.getByRole('button', { name: 'Manage models' }).click()
    const catalog = page.getByRole('region', { name: 'model catalog' })
    const cards = page.getByRole('list', { name: 'favorite models' })
    await expect(catalog).toBeVisible()
    await boxOf(page, '[role="dialog"]')
    const before = await catalog.boundingBox()
    // All in view, so that nothing but a star can move the catalog.
    const models = ['acme', 'borealis'].flatMap((provider) =>
      [1, 2, 3].map((n) => `${provider}::model-${n}`),
    )
    for (const [index, id] of models.entries()) {
      await catalog.locator(`[data-model-option="${id}"]`).click()
      await expect(
        cards.getByRole('button', { name: /from favorites/ }),
      ).toHaveCount(index + 1)
      await boxOf(page, '[role="dialog"]')
      expect(await catalog.boundingBox()).toEqual(before)
    }
    // The first is where iii's new chats begin, and says so.
    await expect(cards.getByText('Default', { exact: true })).toHaveCount(1)
    await cards
      .getByRole('button', { name: /Remove Acme Model 1 from/i })
      .press('Enter')
    await expect(cards).toBeFocused()
  })
}

test('the picker opens at one size whatever effort the model takes', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 900 })
  await openPicker(page)
  const withSlider = await boxOf(page, DESKTOP_BOX)
  await search(page, 'acme model 3')()
  await page.locator('[data-model-option="acme::model-3"]').click()
  await expect(page.locator(DESKTOP_BOX)).toHaveCount(0)
  await page.locator('button[aria-label^="model"]').click()
  await expect(page.getByText('Fixed for this model')).toBeVisible()
  const fixed = await boxOf(page, DESKTOP_BOX)
  expect({ y: fixed.y, height: fixed.height }).toEqual({
    y: withSlider.y,
    height: withSlider.height,
  })
})

for (const at of ['left', 'right']) {
  test(`a longer label does not move the picker: trigger on the ${at}`, async ({
    page,
  }) => {
    await page.setViewportSize({ width: 1280, height: 900 })
    await openPicker(page, `?at=${at}`)
    const trigger = page.locator('button[aria-label^="model"]')
    const label = await trigger.boundingBox()
    const effort = (level: string) => () =>
      page.locator(`[data-effort-level="${level}"]`).click()
    await walk(page, DESKTOP_BOX, [
      ['the default effort', effort('default')],
      ['the longest effort', effort('xhigh')],
      ['fast', () => page.getByRole('switch').click()],
    ])
    // The label did change its size, or this would prove nothing.
    expect((await trigger.boundingBox())?.width).not.toBe(label?.width)
  })
}

/** How far the menu's right edge and foot are from its trigger. */
async function gapOf(page: Page) {
  const menu = await boxOf(page, DESKTOP_BOX)
  const trigger = await page
    .locator('button[aria-label^="model"]')
    .boundingBox()
  if (!trigger) throw new Error('no trigger')
  return [
    Math.round(trigger.x + trigger.width - menu.x - menu.width),
    Math.round(trigger.y - menu.y - menu.height),
    menu.height > 300 ? 'open' : 'collapsed',
  ]
}

test('the picker stays beside a trigger that gets narrower', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 900 })
  await openPicker(page, '?at=wide')
  const gap = () => gapOf(page)
  expect(await gap()).toEqual([0, 6, 'open'])
  // A panel opened beside the chat takes the width from the trigger.
  await page.locator('main').evaluate((main) => {
    main.style.marginRight = '400px'
  })
  await expect.poll(gap).toEqual([0, 6, 'open'])
  // An effort picked there still moves nothing, and neither does the way back.
  await page.locator('[data-effort-level="xhigh"]').click()
  await expect.poll(gap).toEqual([0, 6, 'open'])
  await page.locator('main').evaluate((main) => {
    main.style.marginRight = '0'
  })
  await expect.poll(gap).toEqual([0, 6, 'open'])
})

test('the picker stays beside its trigger when the layout moves', async ({
  page,
}) => {
  await page.setViewportSize({ width: 760, height: 1100 })
  await openPicker(page)
  const gap = () => gapOf(page)
  // A tablet turned on its side: the sheet gives way to the menu.
  // It mounts while the page is still turning, and settles within a second.
  await page.setViewportSize({ width: 1100, height: 760 })
  await expect.poll(gap).toEqual([0, 6, 'open'])
  // A panel opened beside the chat: the window keeps its size.
  await page.locator('main').evaluate((main) => {
    main.style.marginRight = '300px'
  })
  await expect.poll(gap).toEqual([0, 6, 'open'])
})

test('a long provider form scrolls in the chat settings sheet', async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 500 })
  await openPage(page, '?at=sheet')
  await page.getByRole('button', { name: /Acme model 1/i }).click()
  await tab(page, 'iii')()
  await page
    .locator('[data-provider-group="acme"]')
    .getByRole('button', { name: 'Configure' })
    .click()
  const panel = page.locator('.configuration-surface')
  await expect(panel).toBeVisible()
  const sheet = await boxOf(page, PHONE_BOX)
  // A real form is longer than this one, without an engine only an error. The
  // panel's own scroller gets the length, so that it is what is tried here.
  await panel.evaluate((el) => {
    const end = document.createElement('div')
    end.dataset.longForm = ''
    end.innerHTML = '<div style="height:900px"></div><button>End</button>'
    el.firstElementChild?.append(end)
  })
  // With the wheel, as a person does: a script could scroll what they cannot.
  await panel.hover({ position: { x: 40, y: 40 } })
  await page.mouse.wheel(0, 2_000)
  const last = page.locator('[data-long-form] button')
  await expect
    .poll(async () => {
      const end = await last.boundingBox()
      return (end?.y ?? 0) + (end?.height ?? 0)
    })
    .toBeLessThanOrEqual(sheet.y + sheet.height)
})

test('the chat settings sheet keeps its box on the model pages', async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 844 })
  await openPage(page, '?at=sheet')
  await page.getByRole('button', { name: /Acme model 1/i }).click()
  await expect(page.getByLabel('filter models')).toBeVisible()
  await walk(page, PHONE_BOX, [
    ['another harness', tab(page, 'acp-codex')],
    ['a harness that is signed out', tab(page, 'acp-grok')],
    ["the chat's harness", tab(page, 'iii')],
    ['a search with one match', search(page, 'cobalt model 3')],
    ['a search with none', search(page, 'nothing here')],
    ['the search cleared', search(page, '')],
    [
      'add a provider',
      () => page.getByRole('button', { name: 'Add a provider' }).click(),
    ],
    ['back from it', back(page)],
    [
      "a provider's settings",
      () =>
        page
          .locator('[data-provider-group="acme"]')
          .getByRole('button', { name: 'Configure' })
          .click(),
    ],
  ])
})

test('the phone sheet keeps its box on every page', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 })
  await openPicker(page)
  await walk(page, PHONE_BOX, [
    ['another harness', tab(page, 'acp-codex')],
    ['a harness that is signed out', tab(page, 'acp-grok')],
    ["the chat's harness", tab(page, 'iii')],
    ['a search with one match', search(page, 'cobalt model 3')],
    ['a search with none', search(page, 'nothing here')],
    ['the search cleared', search(page, '')],
    [
      'add a provider',
      () => page.getByRole('button', { name: 'Add a provider' }).click(),
    ],
    ['back from it', back(page)],
    [
      "a provider's settings",
      () =>
        page
          .locator('[data-provider-group="acme"]')
          .getByRole('button', { name: 'Configure' })
          .click(),
    ],
    ['back from them', back(page)],
  ])
})

test('a harness, its model and the effort on a phone', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 })
  await openPicker(page)
  const box = await boxOf(page, PHONE_BOX)
  await tab(page, 'acp-codex')()
  await page.locator('[data-model-option="nova::model-2"]').click()
  await page.getByRole('button', { name: 'Xhigh reasoning effort' }).click()
  expect(await boxOf(page, PHONE_BOX)).toEqual(box)
  // Nothing in it is wider than the screen.
  expect(
    await page
      .locator('[data-model-panel]')
      .evaluate((panel) => panel.scrollWidth - panel.clientWidth),
  ).toBe(0)
  await page.getByRole('button', { name: 'Close model picker' }).click()
  await expect(page.locator('button[aria-label^="model"]')).toHaveAttribute(
    'aria-label',
    /Nova model 2.*reasoning effort: xhigh/i,
  )
})
