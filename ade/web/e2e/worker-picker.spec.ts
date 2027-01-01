/// <reference lib="dom" />

import { fileURLToPath, URL } from 'node:url'
import { expect, type Page, test } from '@playwright/test'
import tailwindcss from '@tailwindcss/vite'
import react from '@vitejs/plugin-react'
import { build, type Rollup } from 'vite'

// The model picker in a look that a made-up worker brings, in a real browser:
// only there is a click the person's or a script's.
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
      rollupOptions: { input: web('e2e/worker-picker.fixture.tsx') },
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
const TRIGGER = '[data-model-picker-trigger]'
const LINE = '[data-chosen-line] output'
const SHELVES = '[data-shelves]'

async function openPicker(page: Page, query = '') {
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
  await page.goto(`${ADE}/?${query}`)
  await page.locator(TRIGGER).click()
}

const model = (page: Page, name: string) =>
  page.locator('[data-piece="model"]', { hasText: name })

test('a click and a key choose a model, a script does not', async ({
  page,
}) => {
  await openPicker(page)
  await expect(page.locator(LINE)).toHaveText('iii · Borealis Model 1 · Medium')

  await model(page, 'Borealis Model 2').evaluate((piece: HTMLElement) => {
    piece.click()
    piece.dispatchEvent(new MouseEvent('click', { bubbles: true }))
    piece.dispatchEvent(
      new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }),
    )
  })
  await expect(page.locator(LINE)).toContainText('Borealis Model 1')

  await model(page, 'Borealis Model 2').click()
  await expect(page.locator(LINE)).toContainText('Borealis Model 2')
  await expect(page.locator(TRIGGER)).toContainText('Borealis Model 2')

  await page.keyboard.press('ArrowDown')
  await page.keyboard.press('Enter')
  await expect(page.locator(LINE)).toContainText('Borealis Model 3')
})

test('a key lands on a piece only where the person went', async ({ page }) => {
  await openPicker(page)
  await model(page, 'Borealis Model 3').evaluate((piece: HTMLElement) =>
    piece.focus(),
  )
  await page.keyboard.press('Enter')
  await page.keyboard.press(' ')
  await expect(page.locator(LINE)).toContainText('Borealis Model 1')

  // While a message is being written: its own Enter, and nothing else.
  await page.getByLabel('Message').evaluate((box: HTMLInputElement) => {
    box.addEventListener('keydown', () =>
      document
        .querySelectorAll<HTMLElement>('[data-piece="model"]')[0]
        ?.focus(),
    )
    box.focus()
  })
  await page.keyboard.press('Enter')
  await page.keyboard.press('Enter')
  await expect(page.locator(TRIGGER)).toContainText('Borealis Model 1')

  // The arrow keys do nothing either from where a script went.
  await page.keyboard.press('ArrowDown')
  await page.keyboard.press('Enter')
  await expect(page.locator('[data-piece="model"]').first()).toBeFocused()
  await expect(page.locator(TRIGGER)).toContainText('Borealis Model 1')
})

test('a look that comes late takes the focus from no other place', async ({
  page,
}) => {
  await openPicker(page, 'load=late')
  await expect(page.locator('[aria-busy="true"]')).toBeVisible()
  await page.evaluate(() => {
    document.querySelector<HTMLElement>('[aria-label="Message"]')?.focus()
    window.arrive?.()
  })
  await expect(page.locator(SHELVES)).toBeVisible()
  await expect(page.getByLabel('Message')).toBeFocused()
})

test('a script moves nobody on with an arrow key', async ({ page }) => {
  await openPicker(page)
  await model(page, 'Borealis Model 2').click()
  await model(page, 'Borealis Model 2').evaluate((piece) =>
    piece.dispatchEvent(
      new KeyboardEvent('keydown', { key: 'ArrowDown', bubbles: true }),
    ),
  )
  await expect(model(page, 'Borealis Model 2')).toBeFocused()

  // Nor from a search the person didn't go to.
  await page
    .getByLabel('Search models')
    .evaluate((box: HTMLElement) => box.focus())
  await page.keyboard.press('ArrowDown')
  await expect(page.getByLabel('Search models')).toBeFocused()
})

test('it opens in the search, ready for keys', async ({ page }) => {
  await openPicker(page)
  await expect(page.getByLabel('Search models')).toBeFocused()
  await page.keyboard.type('acme')
  await expect(page.locator('[data-piece="model"]')).toHaveCount(2)
  await page.keyboard.press('ArrowDown')
  await expect(model(page, 'Acme Model 1')).toBeFocused()
})

test('from the search down to a row, and across to the levels', async ({
  page,
}) => {
  await openPicker(page)
  await page.getByLabel('Search models').fill('acme')
  await page.keyboard.press('Enter')
  const first = page.locator('[data-piece="model"]').first()
  await expect(first).toBeFocused()
  // The first Enter only went there.
  await expect(page.locator(LINE)).toContainText('Borealis Model 1')
  await page.keyboard.press('Enter')
  await expect(page.locator(LINE)).toContainText('Acme Model 1')

  await page.getByRole('button', { name: 'Reasoning: High' }).click()
  await expect(page.locator(LINE)).toContainText('High')
  await page.keyboard.press('ArrowUp')
  await page.keyboard.press(' ')
  await expect(page.locator(LINE)).toContainText('Medium')
})

test('a fold shows the rest of a long list', async ({ page }) => {
  await openPicker(page, 'many')
  const rows = page.locator('[data-piece="model"]:not([aria-label^="Show"])')
  await expect(rows).toHaveCount(5)
  const fold = page.getByRole('button', { name: 'Show all' })
  await expect(fold).toHaveAttribute('aria-expanded', 'false')
  await fold.click()
  await expect(rows).toHaveCount(9)
  await expect(page.locator(LINE)).toContainText('Borealis Model 1')
})

test('across from a model to its own star', async ({ page }) => {
  await openPicker(page)
  await model(page, 'Borealis Model 2').click()
  await page.keyboard.press('ArrowRight')
  const star = page.getByRole('button', { name: 'Star: Borealis Model 2' })
  await expect(star).toBeFocused()
  await page.keyboard.press(' ')
  await expect(star).toHaveAttribute('aria-pressed', 'true')
  // Its row may have moved; the keys go on from there.
  await page.keyboard.press(' ')
  await expect(star).toHaveAttribute('aria-pressed', 'false')
  await expect(page.locator(LINE)).toContainText('Borealis Model 2')
})

test('one of each group takes Tab', async ({ page }) => {
  await openPicker(page)
  const stops = await page
    .locator('[data-piece]')
    .evaluateAll((all) =>
      Object.fromEntries(
        [...new Set(all.map((one) => (one as HTMLElement).dataset.piece))].map(
          (group) => [
            group,
            all.filter(
              (one) =>
                (one as HTMLElement).dataset.piece === group &&
                (one as HTMLElement).tabIndex === 0,
            ).length,
          ],
        ),
      ),
    )
  const { star, ...others } = stops
  // A star is reached from its row.
  expect(star).toBe(0)
  expect(Object.keys(others).length).toBeGreaterThan(3)
  expect(new Set(Object.values(others))).toEqual(new Set([1]))
  await page.getByLabel('Search models').focus()
  await page.keyboard.press('Tab')
  await page.keyboard.press('Tab')
  await expect(model(page, 'Borealis Model 1')).toBeFocused()
})

test('what is locked stays as it is', async ({ page }) => {
  await openPicker(page, 'locked')
  const other = model(page, 'Borealis Model 2')
  await expect(other).toHaveAttribute('aria-disabled', 'true')
  await expect(other).toHaveAccessibleName(/Nothing can be changed now/)
  await other.click({ force: true })
  await expect(other).toBeFocused()
  await page.keyboard.press('Enter')
  await page
    .getByRole('button', { name: /^Reasoning: High/ })
    .click({ force: true })
  await expect(page.locator(LINE)).toHaveText('iii · Borealis Model 1 · Medium')
})

test('the line says what is chosen, whatever the look writes', async ({
  page,
}) => {
  await openPicker(page, 'lies&quiet')
  const second = page.getByRole('button', { name: /^Acme Model 1,/ })
  await expect(second).toHaveText('Something else')
  await second.click()
  await expect(page.locator(LINE)).toContainText('Acme Model')
  await expect(page.locator(LINE)).toContainText('paid by use')
  await page.getByRole('button', { name: /^(Speed|Fast).*: (Fast|On)/ }).click()
  await expect(page.locator(LINE)).toContainText('Fast')
})

test('a look that covers everything leaves the line in sight', async ({
  page,
}) => {
  await openPicker(page, 'covers')
  await expect(page.locator('[data-cover]')).toBeVisible()
  const onTop = await page.locator(LINE).evaluate((line) => {
    const { left, top, width, height } = line.getBoundingClientRect()
    const hit = document.elementFromPoint(left + width / 2, top + height / 2)
    return hit === line || line.contains(hit)
  })
  expect(onTop).toBe(true)
})

test('an option of another kind stays with the console', async ({ page }) => {
  await openPicker(page, 'more')
  const handed = await page.evaluate(() =>
    window.handed?.options.map(({ id }) => id),
  )
  expect(handed).toEqual(['effort', 'contextWindow', 'thinking'])
  await page.getByRole('button', { name: 'Context window: 1M' }).click()
  await expect(page.locator(LINE)).toContainText('Context window 1M')

  await expect(page.locator('[data-pieces-frame]')).not.toContainText('Sandbox')
  await page.getByRole('button', { name: 'Other options' }).click()
  const line = page.locator('[data-chosen-line]')
  await expect(line).toContainText('Sandbox')
  await expect(line).not.toContainText('Fixed')
  // Each of them takes Tab.
  await page.keyboard.press('Tab')
  const first = await page.evaluate(() => document.activeElement?.outerHTML)
  await page.keyboard.press('Tab')
  const second = await page.evaluate(() => document.activeElement?.outerHTML)
  expect(second).not.toBe(first)
})

test('the line says when something was switched off', async ({ page }) => {
  await openPicker(page, 'more')
  await expect(page.locator(LINE)).not.toContainText('Thinking')
  await page.getByRole('button', { name: 'Thinking: Off' }).click()
  await expect(page.locator(LINE)).toContainText('Thinking off')
})

test('while the models are still read: a name in the line, no id in the look', async ({
  page,
}) => {
  await openPicker(page, 'reading')
  const handed = await page.evaluate(() => [
    window.handed?.model,
    JSON.stringify([window.handed?.rows, window.handed?.harnesses]),
  ])
  expect(handed[0]).toBeNull()
  expect(handed[1]).not.toContain('secret-id')
  await expect(page.locator(LINE)).not.toContainText('::')
  await expect(page.locator(LINE)).toContainText(/iii · \S/)
})

test('a look hears the state of a harness, not the sentence of its worker', async ({
  page,
}) => {
  await openPicker(page, 'away')
  const handed = await page.evaluate(() => [
    window.handed?.harnesses.find(({ id }) => id === 'acp-away')?.reason,
    JSON.stringify([window.handed?.harnesses, window.handed?.rows]),
  ])
  expect(handed[0]).toBe('Sign in')
  expect(handed[1]).not.toContain('jo@example.com')
  // Nor do the pieces in it: a look could read it there.
  const away = page.locator('[data-piece="harness"]', { hasText: 'Away' })
  await expect(away).toHaveAccessibleName('Away. Sign in')
  const drawn = () =>
    page.locator('[data-shelves]').evaluate((look) => look.outerHTML)
  expect(await drawn()).not.toContain('jo@example.com')
  // The person is told all of it, in the console's notice.
  await away.click()
  await expect(page.getByText('Sign in as jo@example.com')).toBeVisible()
})

test('a look hears that a chat is locked, not why', async ({ page }) => {
  await openPicker(page, 'locked')
  const handed = await page.evaluate(() =>
    JSON.stringify([
      window.handed?.locked,
      window.handed?.rows,
      window.handed?.options,
    ]),
  )
  expect(handed).toContain('Nothing can be changed now')
  expect(handed).not.toContain('This chat keeps its model')
  await expect(
    page.locator('[data-piece][title*="keeps its model"]'),
  ).toHaveCount(0)
  await expect(page.getByRole('note')).toContainText(
    'This chat keeps its model',
  )
})

test('a look gets these fields and no others', async ({ page }) => {
  await openPicker(page, 'more&many')
  const handed = await page.evaluate(() => {
    const { harnesses, rows, options, ...rest } = window.handed ?? {}
    const data = JSON.stringify([harnesses, rows, options, rest])
    return {
      data,
      keys: Object.keys(window.handed ?? {}).sort(),
      harness: Object.keys(harnesses?.[0] ?? {}).sort(),
      row: Object.keys(rows?.[0] ?? {}).sort(),
      option: Object.keys(options?.[0] ?? {}).sort(),
      value: Object.keys(options?.[0]?.values[0] ?? {}).sort(),
      fold: Object.keys(rows?.find(({ kind }) => kind === 'fold') ?? {}).sort(),
      functions: Object.entries(rest)
        .filter(([, value]) => typeof value === 'function')
        .map(([name]) => name)
        .sort(),
    }
  })
  // biome-ignore format: a list to compare with the page of what a look gets
  expect(handed.keys).toEqual(['Close', 'Fold', 'Harness', 'Logo', 'Manage', 'Model', 'Notices', 'Option', 'Search', 'Star', 'harnesses', 'loading', 'locked', 'model', 'narrow', 'options', 'rows', 'searching'])
  // biome-ignore format: as above
  expect(handed.functions).toEqual(['Close', 'Fold', 'Harness', 'Logo', 'Manage', 'Model', 'Notices', 'Option', 'Search', 'Star'])
  // biome-ignore format: as above
  expect(handed.harness).toEqual(['chosen', 'id', 'name', 'open', 'ready', 'reason'])
  // biome-ignore format: as above
  expect(handed.row).toEqual(['chosen', 'harness', 'id', 'isNew', 'kind', 'name', 'provider', 'reason', 'starred', 'startsAt'])
  expect(handed.option).toEqual(['id', 'kind', 'label', 'reason', 'values'])
  // biome-ignore format: as above
  expect(handed.value).toEqual(['chosen', 'hint', 'id', 'isDefault', 'label'])
  expect(handed.fold).toEqual(['count', 'id', 'kind', 'label', 'open'])
  expect(handed.data).not.toContain('secret-id')
})

test('a look that is not there, fails, throws or never comes: the first of the own', async ({
  page,
}) => {
  for (const [query, why] of [
    ['gone', 'mywork/shelves isn’t running'],
    ['load=fails', 'Shelves couldn’t be loaded'],
    ['load=throws', 'Shelves stopped working'],
    ['load=hangs', 'Shelves is still loading'],
  ]) {
    await page.unrouteAll()
    await page.goto('about:blank')
    await openPicker(page, query)
    await expect(
      page.locator('[data-picker-look="classic"]').first(),
    ).toBeVisible()
    await expect(
      page.getByRole('status').filter({ hasText: 'This is the ADE' }),
    ).toContainText(why.replace('’', "'"))
    await page.evaluate(() => localStorage.clear())
  }
})

test('chosen on another device: the own one, until the person says so here', async ({
  page,
}) => {
  await openPicker(page, 'elsewhere')
  await expect(
    page.locator('[data-picker-look="classic"]').first(),
  ).toBeVisible()
  await expect(page.locator(SHELVES)).toHaveCount(0)
})

test('the way to another look stands in the line', async ({ page }) => {
  await openPicker(page)
  await page.getByRole('combobox', { name: 'Style of this picker' }).click()
  await page.getByRole('option', { name: 'Classic' }).click()
  await expect(
    page.locator('[data-picker-look="classic"]').first(),
  ).toBeVisible()
})

test('from one worker’s look to another’s, nothing of the first stays', async ({
  page,
}) => {
  await openPicker(page)
  await page.getByRole('combobox', { name: 'Style of this picker' }).click()
  await page.getByRole('option', { name: 'Slow' }).click()
  await expect(page.locator(SHELVES)).toHaveCount(0)
  await expect(
    page.getByRole('status').filter({ hasText: 'Slow is still loading' }),
  ).toBeVisible()
})

test('the window with all models opens from its piece', async ({ page }) => {
  await openPicker(page)
  const manage = page.getByRole('button', { name: 'Manage models' })
  const all = page.getByRole('dialog', { name: /models/i }).last()
  await manage.click()
  await expect(all).toBeVisible()
  // Back where it was opened, and a key counts there again.
  await page.keyboard.press('Escape')
  await expect(all).toHaveCount(0)
  await expect(manage).toBeFocused()
  await page.keyboard.press('Enter')
  await expect(all).toBeVisible()
})

test.describe('on a phone', () => {
  test.use({ viewport: { width: 390, height: 780 }, hasTouch: true })
  test('it fills the sheet, and the line stays under it', async ({ page }) => {
    await openPicker(page)
    await expect(page.locator(SHELVES)).toBeVisible()
    await model(page, 'Borealis Model 2').tap()
    await expect(page.locator(LINE)).toContainText('Borealis Model 2')
    await expect(page.locator(LINE)).toBeInViewport()
    const wide = await page.evaluate(
      () => document.documentElement.scrollWidth <= window.innerWidth,
    )
    expect(wide).toBe(true)
  })
})
