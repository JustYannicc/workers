/// <reference lib="dom" />

import { expect, type Page, test } from '@playwright/test'
import { fixturePage } from './fixture-page'

// The controls every worker page gets from the console, by keyboard, in a real
// browser and without an engine. They say what a page and a person rely on,
// not which library draws it: whatever comes under a control has to pass them.
const ADE = 'http://ade.test'

// One build for the file: the tests share a worker.
test.describe.configure({ mode: 'default' })
test.use({ channel: process.env.CONSOLE_E2E_BROWSER_CHANNEL, video: 'off' })

let answer: Awaited<ReturnType<typeof fixturePage>>

test.beforeAll(async () => {
  test.setTimeout(240_000)
  answer = await fixturePage('shared-controls.fixture.tsx', 'light')
})

async function open(page: Page, control: string) {
  await page.route('**/*', answer)
  await page.goto(`${ADE}/`)
  await page.waitForFunction(() => 'showControl' in window)
  await page.evaluate(
    (name) =>
      (
        window as unknown as { showControl: (name: string) => void }
      ).showControl(name),
    control,
  )
  await page.getByRole('button', { name: 'Before' }).focus()
}

/** What the control told the page since the last look. */
const said = (page: Page) =>
  page.evaluate(() =>
    (window as unknown as { said: string[] }).said.splice(0).join(', '),
  )
const press = async (page: Page, ...keys: string[]) => {
  for (const key of keys) await page.keyboard.press(key)
}
const focused = (page: Page) => page.locator(':focus')

test('a select: opens on the chosen entry, letters find, Escape keeps the choice', async ({
  page,
}) => {
  await open(page, 'select')
  await press(page, 'Tab')
  const select = page.getByRole('combobox', { name: 'Fruit' })
  await expect(select).toBeFocused()

  await press(page, 'Enter')
  await expect(page.getByRole('option', { name: 'Apple' })).toBeFocused()
  // The first entry is the first: nobody lands at the end by accident.
  await press(page, 'ArrowUp')
  await expect(page.getByRole('option', { name: 'Apple' })).toBeFocused()
  await press(page, 'b')
  await expect(page.getByRole('option', { name: 'Banana' })).toBeFocused()
  await press(page, 'Escape')
  await expect(page.getByRole('listbox')).toHaveCount(0)
  await expect(select).toBeFocused()
  expect(await said(page)).toBe('')

  await press(page, 'Enter', 'ArrowDown', 'ArrowDown', 'Enter')
  await expect(select).toBeFocused()
  await expect(select).toHaveText('Blueberry')
  expect(await said(page)).toBe('fruit Blueberry')

  // What can't be chosen isn't, whether the keys reach it or pass it by.
  await press(page, 'Enter')
  await expect(page.getByRole('option', { name: 'Blueberry' })).toBeFocused()
  await press(page, 'Home')
  await expect(page.getByRole('option', { name: 'Apple' })).toBeFocused()
  await press(page, 'End')
  await expect(focused(page)).toHaveText(/Blueberry|Cherry/)
  await press(page, 'Enter', 'Escape')
  expect(await said(page)).not.toContain('Cherry')
})

test('a closed select takes a letter as a choice', async ({ page }) => {
  await open(page, 'select')
  await press(page, 'Tab')
  const select = page.getByRole('combobox', { name: 'Fruit' })
  await expect(select).toBeFocused()
  // A closed select may only get to know its entries a moment after the focus.
  await expect(async () => {
    if ((await select.textContent()) === 'Apple') await press(page, 'b')
    await expect(select).toHaveText('Banana', { timeout: 500 })
  }).toPass({ timeout: 15_000 })
  await expect(page.getByRole('listbox')).toHaveCount(0)
  expect(await said(page)).toBe('fruit Banana')
})

test('a menu: arrows go round, a letter finds, a check keeps it open', async ({
  page,
}) => {
  await open(page, 'menu')
  await press(page, 'Tab', 'Enter')
  await expect(page.getByRole('menuitem', { name: 'Open' })).toBeFocused()
  await expect(
    page.locator('[aria-haspopup="menu"][data-popup-open]'),
  ).toHaveCount(1)

  await press(page, 'ArrowDown')
  await expect(page.getByRole('menuitem', { name: 'Move' })).toBeFocused()
  await press(page, 'Enter')
  await expect(page.getByRole('menu')).toBeVisible()
  expect(await said(page)).toBe('')

  await press(page, 'ArrowDown', 'Enter')
  const pin = page.getByRole('menuitemcheckbox', { name: 'Pin' })
  await expect(pin).toBeFocused()
  await expect(pin).toBeChecked()
  expect(await said(page)).toBe('pinned true')

  await press(page, 'ArrowDown', 'ArrowDown')
  await expect(page.getByRole('menuitem', { name: 'Open' })).toBeFocused()
  await press(page, 'd', 'Enter')
  await expect(page.getByRole('menu')).toHaveCount(0)
  await expect(page.getByRole('button', { name: 'Actions' })).toBeFocused()
  expect(await said(page)).toBe('delete')
})

test('a menu gives the focus back: Escape, a click beside it', async ({
  page,
}) => {
  await open(page, 'menu')
  const actions = page.getByRole('button', { name: 'Actions' })
  await press(page, 'Tab', 'ArrowUp')
  await expect(page.getByRole('menuitem', { name: 'Delete' })).toBeFocused()
  await press(page, 'Escape')
  await expect(actions).toBeFocused()

  await press(page, 'Enter')
  await expect(page.getByRole('menu')).toBeVisible()
  // The click only closes the menu: it presses nothing under it.
  const after = await page.getByText('After').boundingBox()
  if (!after) throw new Error('"After" is not on the page')
  await page.mouse.click(after.x + after.width / 2, after.y + after.height / 2)
  await expect(page.getByRole('menu')).toHaveCount(0)
  await expect(actions).toBeFocused()
  expect(await said(page)).toBe('')
})

test('a dialog: keeps the focus in, says its name, gives the focus back', async ({
  page,
}) => {
  await open(page, 'dialog')
  await press(page, 'Tab', 'Enter')
  const dialog = page.getByRole('dialog', { name: 'Rename chat' })
  await expect(dialog).toBeVisible()
  await expect(dialog).toHaveAccessibleDescription('Only the title.')
  await expect(page.getByRole('searchbox', { name: 'Find' })).toBeFocused()

  for (let i = 0; i < 12; i++) {
    await press(page, 'Tab')
    await expect(dialog.locator(':focus')).toHaveCount(1)
  }
  await press(page, 'Escape')
  await expect(dialog).toHaveCount(0)
  await expect(page.getByRole('button', { name: 'Rename' })).toBeFocused()
})

test('in a dialog, Escape closes only what is on top', async ({ page }) => {
  await open(page, 'dialog')
  await press(page, 'Tab', 'Enter')
  const dialog = page.getByRole('dialog', { name: 'Rename chat' })
  const find = page.getByRole('searchbox', { name: 'Find' })
  await expect(find).toBeFocused()

  // A search field empties first.
  await page.keyboard.type('abc')
  await press(page, 'Escape')
  await expect(find).toHaveValue('')
  await expect(dialog).toBeVisible()

  const fruit = page.getByRole('combobox', { name: 'Fruit' })
  await fruit.focus()
  await press(page, 'Enter')
  await expect(page.getByRole('option', { name: 'Apple' })).toBeFocused()
  await press(page, 'Escape')
  await expect(page.getByRole('listbox')).toHaveCount(0)
  await expect(dialog).toBeVisible()
  await expect(fruit).toBeFocused()
  // And its list can be used with the pointer, over the dialog.
  await fruit.click()
  await page.getByRole('option', { name: 'Banana' }).click()
  await expect(fruit).toHaveText('Banana')
  // Choosing there is no click outside: the dialog never closed meanwhile.
  expect(await said(page)).toBe('dialog true, fruit Banana')

  await page.getByRole('button', { name: 'Delete', exact: true }).focus()
  await press(page, 'Enter')
  const question = page.getByRole('alertdialog', { name: 'Delete it?' })
  // Enter never confirms by accident.
  await expect(question.getByRole('button', { name: 'Cancel' })).toBeFocused()
  await press(page, 'Escape')
  await expect(question).toHaveCount(0)
  await expect(dialog).toBeVisible()
  expect(await said(page)).toBe('')
})

test('tabs: arrows only move, Enter shows the panel', async ({ page }) => {
  await open(page, 'tabs')
  await press(page, 'Tab')
  await expect(page.getByRole('tab', { name: 'Chat' })).toBeFocused()

  await press(page, 'End')
  await expect(page.getByRole('tab', { name: 'Traces' })).toBeFocused()
  // A tab can load a lot: passing by starts nothing.
  await expect(page.getByRole('tabpanel')).toHaveText('The chat')
  await press(page, 'Enter')
  await expect(page.getByRole('tabpanel', { name: 'Traces' })).toBeVisible()
  await expect(page.getByRole('tabpanel', { name: 'Chat' })).toHaveCount(0)
  expect(await said(page)).toBe('tab traces')

  await press(page, 'ArrowRight')
  await expect(page.getByRole('tab', { name: 'Chat' })).toBeFocused()
  await press(page, 'ArrowRight', 'Enter')
  expect(await said(page)).toBe('')
})

test('disabled focus, radio navigation and range fields survive a keyboard submit', async ({
  page,
}) => {
  await open(page, 'choices')
  await press(page, 'Tab')
  await expect(page.getByRole('button', { name: 'Explain' })).toBeFocused()
  await press(page, 'Tab')
  await expect(page.getByRole('radio', { name: 'Free' })).toBeFocused()
  await press(page, 'ArrowRight')
  const pro = page.getByRole('radio', { name: 'Pro' })
  await expect(pro).toBeFocused()
  await expect(pro).toBeChecked()
  await press(page, 'Enter')
  expect(await said(page)).toBe('')
  await press(page, 'Tab')
  const thumbs = page.getByRole('slider', { name: 'Hours' })
  await expect(thumbs.first()).toBeFocused()
  await press(page, 'ArrowRight', 'Tab')
  await expect(thumbs.last()).toBeFocused()
  await press(page, 'ArrowLeft', 'Tab', 'Enter')
  expect(await said(page)).toBe('submit pro+3+7')
})

test('a switch and a checkbox: Space, Enter and the form', async ({ page }) => {
  await open(page, 'form')
  await press(page, 'Tab')
  const sound = page.getByRole('switch', { name: 'Sound' })
  await expect(sound).toBeFocused()
  await press(page, 'Space')
  await expect(sound).toBeChecked()
  // A switch is no field: Enter turns it, it doesn't send the form.
  await press(page, 'Enter')
  await expect(sound).not.toBeChecked()
  expect(await said(page)).toBe('sound true, sound false')

  await press(page, 'Tab', 'Space')
  await expect(page.getByRole('checkbox', { name: 'Agree' })).toBeChecked()
  await press(page, 'Enter')
  expect(await said(page)).toBe('agree true, submit agree')
  await page.getByText('Agree').click()
  await expect(page.getByRole('checkbox', { name: 'Agree' })).not.toBeChecked()
})

test('a popover: takes the focus, Escape gives it back, Tab leaves it', async ({
  page,
}) => {
  await open(page, 'popover')
  await press(page, 'Tab', 'Enter')
  await expect(page.getByRole('textbox', { name: 'Name' })).toBeFocused()
  await press(page, 'Escape')
  await expect(page.getByRole('button', { name: 'Filter' })).toBeFocused()
  expect(await said(page)).toBe('popover true, popover false')

  await press(page, 'Enter')
  await expect(page.getByRole('textbox', { name: 'Name' })).toBeFocused()
  await press(page, 'Tab')
  await expect(page.getByRole('textbox', { name: 'Name' })).toHaveCount(0)
  await expect(page.getByRole('button', { name: 'After' })).toBeFocused()
})

test('segments: arrows only move, Space chooses', async ({ page }) => {
  await open(page, 'segments')
  await press(page, 'Tab', 'ArrowRight')
  await expect(focused(page)).toHaveText('Board')
  expect(await said(page)).toBe('')
  await press(page, 'Space')
  expect(await said(page)).toBe('view board')
})

test('what opens outside the page stays under the page’s own styles', async ({
  page,
}) => {
  for (const [control, popup] of [
    ['select', 'listbox'],
    ['menu', 'menu'],
    ['dialog', 'dialog'],
    ['popover', 'dialog'],
  ] as const) {
    await open(page, control)
    await press(page, 'Tab', 'Enter')
    await expect(
      page.locator('[data-iii-ui="shop"]').getByRole(popup),
    ).toBeVisible()
  }
})

test('a menu in a dialog: keys, pointer, its submenu, and the dialog stays', async ({
  page,
}) => {
  await open(page, 'menuInDialog')
  await press(page, 'Tab', 'Enter')
  const dialog = page.getByRole('dialog', { name: 'Edit chat' })
  const more = page.getByRole('button', { name: 'More' })
  await expect(dialog).toBeVisible()
  await more.focus()
  await press(page, 'Enter')
  await expect(page.getByRole('menuitem', { name: 'Copy' })).toBeFocused()
  await press(page, 'ArrowDown', 'ArrowRight')
  await expect(page.getByRole('menuitem', { name: 'Work' })).toBeFocused()
  await press(page, 'ArrowLeft')
  await expect(page.getByRole('menuitem', { name: 'Move to' })).toBeFocused()
  await press(page, 'Escape')
  await expect(page.getByRole('menu')).toHaveCount(0)
  await expect(dialog).toBeVisible()
  await expect(more).toBeFocused()

  await more.click()
  await page.getByRole('menuitem', { name: 'Move to' }).hover()
  await page.getByRole('menuitem', { name: 'Home' }).click()
  await expect(page.getByRole('menu')).toHaveCount(0)
  await expect(dialog).toBeVisible()

  // A click on the dialog's own field only closes the menu.
  await more.click()
  const title = await page.getByLabel('Title').boundingBox()
  if (!title) throw new Error('no title')
  await page.mouse.click(title.x + title.width / 2, title.y + title.height / 2)
  await expect(page.getByRole('menu')).toHaveCount(0)
  await expect(dialog).toBeVisible()
  await expect(more).toBeFocused()
  expect(await said(page)).toBe('dialog true, home')
})

test.describe('on a phone', () => {
  test.use({
    viewport: { width: 390, height: 780 },
    hasTouch: true,
    isMobile: true,
  })

  test('a menu and its submenu by touch, inside the screen', async ({
    page,
  }) => {
    await open(page, 'menuInDialog')
    await page.getByRole('button', { name: 'Edit' }).tap()
    await page.getByRole('button', { name: 'More' }).tap()
    await page.getByRole('menuitem', { name: 'Move to' }).tap()
    const work = page.getByRole('menuitem', { name: 'Work' })
    await expect(work).toBeVisible()
    for (const menu of await page.getByRole('menu').all()) {
      const box = await menu.boundingBox()
      if (!box) throw new Error('no menu')
      expect(box.x).toBeGreaterThanOrEqual(0)
      expect(box.x + box.width).toBeLessThanOrEqual(390)
    }
    await work.tap()
    await expect(page.getByRole('menu')).toHaveCount(0)
    await expect(page.getByRole('dialog', { name: 'Edit chat' })).toBeVisible()
    expect(await said(page)).toBe('dialog true, work')
  })
})

test('a second dialog gives focus back to the first and then to the page', async ({
  page,
}) => {
  await open(page, 'nestedDialogs')
  await press(page, 'Tab', 'Enter')
  const details = page.getByRole('button', { name: 'Open details' })
  await expect(details).toBeFocused()
  await press(page, 'Enter')
  const inner = page.getByRole('dialog', { name: 'Details' })
  await expect(inner.getByRole('button', { name: 'Finish' })).toBeFocused()
  await press(page, 'Escape')
  await expect(inner).toHaveCount(0)
  await expect(details).toBeFocused()
  await press(page, 'Escape')
  await expect(page.getByRole('dialog')).toHaveCount(0)
  await expect(page.getByRole('button', { name: 'Open editor' })).toBeFocused()
})

test('an alert waits for an answer on outside press and focuses Cancel', async ({
  page,
}) => {
  await open(page, 'alert')
  await press(page, 'Tab', 'Enter')
  const alert = page.getByRole('alertdialog', { name: 'Discard changes?' })
  await expect(alert).toHaveAccessibleDescription('Unsaved edits will be lost.')
  const cancel = alert.getByRole('button', { name: 'Keep editing' })
  await expect(cancel).toBeFocused()
  await page.mouse.click(4, 4)
  await expect(alert).toBeVisible()
  await cancel.click()
  await expect(alert).toHaveCount(0)
  await expect(page.getByRole('button', { name: 'Ask' })).toBeFocused()
})

test('a side sheet sits on its requested edge and closes with Escape', async ({
  page,
}) => {
  await open(page, 'sheet')
  await press(page, 'Tab', 'Enter')
  const panel = page.getByRole('dialog', { name: 'Panel' })
  await expect(panel.getByRole('textbox', { name: 'Name' })).toBeFocused()
  await expect.poll(async () => (await panel.boundingBox())?.x).toBe(0)
  await press(page, 'Escape')
  await expect(panel).toHaveCount(0)
  await expect(page.getByRole('button', { name: 'Show panel' })).toBeFocused()
})

test.describe('phone sheet', () => {
  test.use({ hasTouch: true, viewport: { width: 390, height: 844 } })

  test('Tab stays inside and Escape and a swipe restore focus', async ({
    page,
  }) => {
    await open(page, 'phoneSheet')
    const trigger = page.getByRole('button', { name: 'Show settings' })
    const sheet = page.getByRole('dialog', { name: 'Settings' })
    const close = sheet.getByRole('button', { name: 'Close' })
    await press(page, 'Tab', 'Enter')
    await expect(close).toBeFocused()
    await press(page, 'Tab')
    await expect(sheet.getByRole('button', { name: 'Change' })).toBeFocused()
    await press(page, 'Shift+Tab')
    await expect(close).toBeFocused()
    await press(page, 'Escape')
    await expect(sheet).toHaveCount(0)
    await expect(trigger).toBeFocused()

    await trigger.tap()
    const grip = sheet.locator('[data-sheet-grip]')
    await grip.waitFor()
    await expect
      .poll(async () => {
        const rect = await sheet.boundingBox()
        return rect && Math.round(rect.y + rect.height)
      })
      .toBe(832)
    const box = await grip.boundingBox()
    if (!box) throw new Error('Missing sheet grip')
    const session = await page.context().newCDPSession(page)
    const point = (dy: number) => ({
      x: box.x + box.width / 2,
      y: box.y + 6 + dy,
    })
    await session.send('Input.dispatchTouchEvent', {
      type: 'touchStart',
      touchPoints: [point(0)],
    })
    for (const dy of [10, 30, 60, 90, 115]) {
      await session.send('Input.dispatchTouchEvent', {
        type: 'touchMove',
        touchPoints: [point(dy)],
      })
    }
    await session.send('Input.dispatchTouchEvent', {
      type: 'touchEnd',
      touchPoints: [],
    })
    await session.detach()
    await expect(sheet).toHaveCount(0)
    await expect(trigger).toBeFocused()
  })
})

test('the image viewer focuses its stage even for an unavailable picture', async ({
  page,
}) => {
  await open(page, 'picture')
  await press(page, 'Tab', 'Enter')
  const viewer = page.getByRole('dialog', { name: 'Image viewer: Garden' })
  await expect(viewer.locator('[data-image-viewer-root]')).toBeFocused()
  await press(page, 'Escape')
  await expect(viewer).toHaveCount(0)
  await expect(page.getByRole('button', { name: 'Show picture' })).toBeFocused()
})

test('a popover inside a dialog accepts input and closes first', async ({
  page,
}) => {
  await open(page, 'popoverInDialog')
  await press(page, 'Tab', 'Enter')
  const dialog = page.getByRole('dialog', { name: 'Options', exact: true })
  const filter = dialog.getByRole('button', { name: 'Filter' })
  await expect(filter).toBeFocused()
  await press(page, 'Enter')
  const input = dialog.getByRole('textbox', { name: 'Filter text' })
  await expect(input).toBeFocused()
  await input.click()
  await page.keyboard.type('abc')
  await expect(input).toHaveValue('abc')
  await press(page, 'Escape')
  await expect(input).toHaveCount(0)
  await expect(filter).toBeFocused()
  await press(page, 'Escape')
  await expect(page.getByRole('button', { name: 'Configure' })).toBeFocused()
})

test('a tooltip stays in its dialog and leaves focus on the trigger', async ({
  page,
}) => {
  await open(page, 'tip')
  await press(page, 'Tab', 'Enter')
  const dialog = page.getByRole('dialog', { name: 'Inspector' })
  const button = dialog.getByRole('button', { name: 'Details' })
  await expect(button).toBeFocused()
  await button.hover()
  await expect(dialog.getByRole('tooltip')).toHaveText('More information')
  await expect(button).toBeFocused()
  await press(page, 'Escape')
  await expect(dialog.getByRole('tooltip')).toHaveCount(0)
  await expect(button).toBeFocused()
  await expect(dialog).toBeVisible()
  await page.mouse.move(0, 0)
  await button.hover()
  await expect(dialog.getByRole('tooltip')).toHaveText('More information')
})

test('a worker select keeps rich labels, open attributes and outside press focus', async ({
  page,
}) => {
  await open(page, 'labeledSelect')
  const trigger = page.getByRole('combobox', { name: 'Letter' })
  await expect(trigger.locator('strong')).toHaveText('Alpha')
  await press(page, 'Tab', 'Enter')
  await expect(page.getByRole('option', { name: 'Alpha' })).toBeFocused()
  await expect(page.locator('[role="combobox"]')).toHaveAttribute(
    'data-popup-open',
    '',
  )
  await page.mouse.click(800, 500)
  await expect(page.getByRole('listbox')).toHaveCount(0)
  await expect(trigger).toBeFocused()
  await expect(trigger).not.toHaveAttribute('data-popup-open')
})
