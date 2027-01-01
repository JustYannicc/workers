/// <reference lib="dom" />

import { fileURLToPath, URL } from 'node:url'
import { expect, type Page, test } from '@playwright/test'
import tailwindcss from '@tailwindcss/vite'
import react from '@vitejs/plugin-react'
import { build, type Rollup } from 'vite'

// An empty chat in a look that a made-up worker brings, in a real browser: only
// there is a click the person's or a script's, and has an area its edges.
const ADE = 'http://ade.test'
const web = (path: string) =>
  fileURLToPath(new URL(`../${path}`, import.meta.url))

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
      rollupOptions: { input: web('e2e/empty-chat.fixture.tsx') },
    },
  })) as Rollup.RollupOutput
  let head = ''
  for (const file of result.output) {
    files.set(
      `/${file.fileName}`,
      file.type === 'chunk' ? file.code : file.source,
    )
    if (file.type === 'chunk' && file.isEntry)
      head += `<script type="module" src="./${file.fileName}"></script>`
    else if (file.fileName.endsWith('.css'))
      head += `<link rel="stylesheet" href="./${file.fileName}">`
  }
  files.set(
    '/',
    `<!doctype html><html data-theme="dark"><head><meta name="viewport" content="width=device-width,initial-scale=1">${head}</head><body class="bg-bg text-ink font-sans"><div id="root"></div></body></html>`,
  )
})

const TYPES: Record<string, string> = { js: 'text/javascript', css: 'text/css' }

async function open(page: Page, look: string) {
  await page.route('**/*', async (route) => {
    const url = new URL(route.request().url())
    const body = url.origin === ADE ? files.get(url.pathname) : undefined
    if (body === undefined) return route.fulfill({ status: 404 })
    return route.fulfill({
      contentType: TYPES[url.pathname.split('.').pop() ?? ''] ?? 'text/html',
      body: typeof body === 'string' ? body : Buffer.from(body),
    })
  })
  await page.goto(`${ADE}/?look=${look}`)
  await expect(page.locator('[data-empty-chat=below]')).toBeAttached()
}
const row = (page: Page, words: string) =>
  page.locator('[data-piece]', { hasText: words })
const message = (page: Page) => page.getByLabel('Message')

test('a click puts the words in the box, a script does not', async ({
  page,
}) => {
  await open(page, 'list')
  await row(page, 'Review my changes').evaluate((piece: HTMLElement) => {
    piece.click()
    piece.focus()
    piece.dispatchEvent(
      new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }),
    )
  })
  await expect(message(page)).toHaveValue('')
  await row(page, 'Review my changes').click()
  await expect(message(page)).toHaveValue(/^Review my current changes/)
  await expect(message(page)).toBeFocused()
  await expect(page.locator('[data-empty-chat=below]')).toHaveAttribute(
    'inert',
    '',
  )
})

test('Tab, an arrow key and Enter do the same', async ({ page }) => {
  await open(page, 'list')
  await message(page).focus()
  await page.keyboard.press('Tab')
  await expect(row(page, 'Explain this project')).toBeFocused()
  await page.keyboard.press('ArrowDown')
  await page.keyboard.press('Enter')
  await expect(message(page)).toHaveValue(/^Review my current changes/)
})

test('a look stays in its area: the message box can be written in', async ({
  page,
}) => {
  await open(page, 'wide')
  await message(page).click()
  await page.keyboard.type('Hello')
  await expect(message(page)).toHaveValue('Hello')
})

test("a script presses none of the console's own suggestions either", async ({
  page,
}) => {
  await open(page, 'ready')
  const card = page.getByRole('button', { name: 'Review my changes' })
  await card.evaluate((one: HTMLElement) => one.click())
  await page
    .getByRole('button', { name: 'Hide suggestions' })
    .evaluate((one: HTMLElement) => one.click())
  await expect(message(page)).toHaveValue('')
  await card.click()
  await expect(message(page)).toHaveValue(/^Review my current changes/)
})

for (const look of ['hidden', 'clipped'])
  test(`a question that can't be seen (${look}) brings the console's own back`, async ({
    page,
  }) => {
    await open(page, look)
    await expect(
      page.getByText('Made up stopped working.').last(),
    ).toBeVisible()
    await expect(page.getByRole('heading', { name: 'What now?' })).toBeVisible()
    await expect(page.getByText('mine')).toHaveCount(0)
  })
