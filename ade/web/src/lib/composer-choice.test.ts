// @vitest-environment jsdom
import { afterEach, beforeEach, expect, it, vi } from 'vitest'

/** `pointers`: the media features this device answers yes to. */
async function open(pointers: string[], [width, height]: [number, number]) {
  vi.stubGlobal('matchMedia', (query: string) => ({
    matches: pointers.includes(query),
  }))
  vi.stubGlobal('screen', { width, height })
  vi.resetModules()
  return import('./composer-choice')
}

const COARSE = '(pointer: coarse)'
const ANY_FINE = '(any-pointer: fine)'

beforeEach(() => {
  localStorage.clear()
  vi.stubEnv('VITE_ADE_COMPOSER', 'rich')
})

afterEach(() => {
  vi.unstubAllGlobals()
  vi.unstubAllEnvs()
})

it.each<[string, string[], [number, number], string]>([
  ['a computer', [ANY_FINE], [1920, 1080], 'rich'],
  ['a computer in a small window', [ANY_FINE], [1280, 720], 'rich'],
  ['a tablet with a trackpad', [COARSE, ANY_FINE], [820, 1180], 'rich'],
  ['a tablet', [COARSE], [820, 1180], 'classic'],
  ['a phone', [COARSE], [412, 915], 'classic'],
  ['a phone on its side', [COARSE], [915, 412], 'classic'],
  ['a phone with a pen', [COARSE, ANY_FINE], [412, 915], 'classic'],
])('starts %s on its composer', async (_device, pointers, screen, expected) => {
  const { loadComposerChoice } = await open(pointers, screen)
  expect(loadComposerChoice()).toBe(expected)
})

it('keeps what was chosen, on either device', async () => {
  const phone = await open([COARSE], [412, 915])
  phone.saveComposerChoice('rich')
  expect(phone.loadComposerChoice()).toBe('rich')
  const computer = await open([ANY_FINE], [1920, 1080])
  computer.saveComposerChoice('classic')
  expect(computer.loadComposerChoice()).toBe('classic')
})

it('starts everybody on classic in a build that does not ask for rich', async () => {
  vi.stubEnv('VITE_ADE_COMPOSER', '')
  const { loadComposerChoice } = await open([ANY_FINE], [1920, 1080])
  expect(loadComposerChoice()).toBe('classic')
})
