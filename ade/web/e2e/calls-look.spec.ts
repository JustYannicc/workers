/// <reference lib="dom" />

import { fileURLToPath, URL } from 'node:url'
import { expect, type Page, test } from '@playwright/test'
import tailwindcss from '@tailwindcss/vite'
import react from '@vitejs/plugin-react'
import { build, type Rollup } from 'vite'

// The calls of a chat in a real browser, no engine: only a browser says how
// much room the words keep and what the chosen look does to a call that waits.
const ADE = 'http://ade.test'
const web = (path: string) =>
  fileURLToPath(new URL(`../${path}`, import.meta.url))

// One build for the file: the tests share a worker.
test.describe.configure({ mode: 'default' })
test.use({
  channel: process.env.CONSOLE_E2E_BROWSER_CHANNEL,
  video: 'off',
  viewport: { width: 760, height: 620 },
  colorScheme: 'light',
  contextOptions: { reducedMotion: 'reduce' },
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
      rollupOptions: { input: web('e2e/calls-look.fixture.tsx') },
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
    `<!doctype html><html><head>${head}</head><body class="font-sans"><div id="root"></div></body></html>`,
  )
})

const TYPES: Record<string, string> = {
  js: 'text/javascript',
  css: 'text/css',
  svg: 'image/svg+xml',
}

interface Fixture extends Window {
  chooseCalls(key: string): void
  applyThemePreference(theme: string): void
  publishDateTimeFormat(format: { date: string; clock: string }): void
}

async function open(page: Page): Promise<void> {
  await page.route('**/*', async (route) => {
    const url = new URL(route.request().url())
    const body = url.origin === ADE ? files.get(url.pathname) : undefined
    if (body === undefined) return route.abort()
    const type = TYPES[url.pathname.split('.').pop() ?? ''] ?? 'text/html'
    return route.fulfill({
      contentType: type,
      body: typeof body === 'string' ? body : Buffer.from(body),
    })
  })
  await page.goto(`${ADE}/`)
  const all = page.locator('.chat-tool-group__head')
  await expect(all).toBeVisible()
  if ((await all.getAttribute('aria-expanded')) !== 'true') await all.click()
  await expect(row(page, 'plain')).toBeVisible()
}

const row = (page: Page, id: string) =>
  page.locator(`.chat-tool-row[data-message-id="${id}"]`)
const choose = (page: Page, key: string) =>
  page.evaluate((key) => (window as unknown as Fixture).chooseCalls(key), key)

/** What one sees of a call, whatever it is made of. */
const looks = (page: Page, id: string) =>
  row(page, id).evaluate((element) =>
    [element, ...element.querySelectorAll('*')].map((node) => {
      const style = getComputedStyle(node)
      const { width, height } = node.getBoundingClientRect()
      return [
        node.className?.toString(),
        style.color,
        style.fontFamily,
        style.fontSize,
        style.display,
        Math.round(width),
        Math.round(height),
      ].join(' ')
    }),
  )

test('a log is drawn as one, and a call that waits stays as it was', async ({
  page,
}) => {
  await open(page)
  const before = { plain: await looks(page, 'plain') }
  await row(page, 'waits').scrollIntoViewIfNeeded()
  const waiting = await looks(page, 'waits')
  await page.screenshot({ path: test.info().outputPath('own.png') })

  await choose(page, 'ade:log')
  await expect(row(page, 'plain').locator('.chat-tool-row__time')).toHaveCount(
    1,
  )
  expect(await looks(page, 'waits')).toEqual(waiting)
  await expect(row(page, 'waits')).toBeInViewport()
  await page.screenshot({ path: test.info().outputPath('log-end.png') })

  await row(page, 'plain').scrollIntoViewIfNeeded()
  await page.screenshot({ path: test.info().outputPath('log.png') })
  const head = row(page, 'plain').locator('.chat-tool-row__head')
  expect((await head.boundingBox())?.height).toBe(24)
  const alert = await row(page, 'failed')
    .locator('.chat-tool-row__title')
    .evaluate((title) => getComputedStyle(title).color)
  const id = row(page, 'failed-id').locator('.chat-tool-row__title *')
  for (const one of await id.all())
    expect(await one.evaluate((part) => getComputedStyle(part).color)).toBe(
      alert,
    )

  await choose(page, 'ade:lines')
  expect(await looks(page, 'plain')).toEqual(before.plain)
})

for (const width of [240, 320, 420])
  for (const theme of ['light', 'dark'])
    test(`the words keep their room at ${width}px, ${theme}`, async ({
      page,
    }) => {
      await page.setViewportSize({ width, height: 620 })
      await open(page)
      await page.evaluate((theme) => {
        const fixture = window as unknown as Fixture
        fixture.applyThemePreference(theme)
        fixture.publishDateTimeFormat({ date: 'system', clock: '12h' })
      }, theme)
      await choose(page, 'ade:log')
      for (const id of ['plain', 'linked', 'long', 'failed']) {
        const line = row(page, id).locator('.chat-tool-row__main')
        const words = line.locator('.chat-tool-row__text')
        const room = (await line.boundingBox())?.width ?? 0
        expect((await words.boundingBox())?.width).toBeGreaterThan(room / 2)
        const state = line.locator('.chat-tool-row__status')
        await expect(state).toBeInViewport({ ratio: 1 })
      }
      await page.screenshot({
        path: test.info().outputPath(`log-${width}-${theme}.png`),
      })
    })

test('the time follows the clock the person chooses', async ({ page }) => {
  await open(page)
  await choose(page, 'ade:log')
  const time = row(page, 'plain').locator('.chat-tool-row__time')
  for (const [clock, shown] of [
    ['24h', /^13:04:\d\d$/],
    ['12h', /^1:04:\d\d.PM$/],
  ] as const) {
    await page.evaluate(
      (clock) =>
        (window as unknown as Fixture).publishDateTimeFormat({
          date: 'system',
          clock,
        }),
      clock,
    )
    await expect(time).toHaveText(shown)
  }
})

test('another look keeps the place and the focus, and is read out', async ({
  page,
}) => {
  await open(page)
  const toggle = row(page, 'linked').locator('.chat-tool-row__toggle')
  await toggle.focus()
  await choose(page, 'ade:log')
  await expect(toggle).toBeFocused()
  await expect(toggle).toHaveAccessibleName(/:04:\d\d.*Done.*docs/)

  const middle = row(page, 'more-12')
  await middle.scrollIntoViewIfNeeded()
  for (const look of ['ade:lines', 'ade:log', 'ade:lines']) {
    await choose(page, look)
    await expect(middle).toBeInViewport()
  }
})
