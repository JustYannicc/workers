import { expect, it } from 'vitest'
import { isPasteAsText, longPaste } from './long-paste'

const LONG = 'a'.repeat(32 * 1024)

it('makes a file of a long text only', async () => {
  expect(longPaste(LONG.slice(1), [])).toBeNull()
  const file = longPaste(LONG, [])
  expect(file).toMatchObject({ name: 'pasted-text.txt', type: 'text/plain' })
  expect(await file?.file?.text()).toBe(LONG)
})

it('counts bytes, not characters', () => {
  expect(longPaste('語'.repeat(10_923), [])).not.toBeNull()
  expect(longPaste('語'.repeat(10_922), [])).toBeNull()
})

it('gives each its own name', () => {
  const present = [{ name: 'Pasted-Text.txt' }, { name: 'pasted-text-2.txt' }]
  expect(longPaste(LONG, present)?.name).toBe('pasted-text-3.txt')
})

it('knows the paste that stays text, also on a Cyrillic layout', () => {
  const keys = { altKey: false, ctrlKey: false, metaKey: true, shiftKey: true }
  expect(isPasteAsText({ key: 'V', code: 'KeyV', ...keys })).toBe(true)
  expect(isPasteAsText({ key: 'М', code: 'KeyV', ...keys })).toBe(true)
  expect(
    isPasteAsText({ key: 'v', code: 'KeyV', ...keys, shiftKey: false }),
  ).toBe(false)
  expect(isPasteAsText({ key: 'k', code: 'KeyV', ...keys })).toBe(false)
})
