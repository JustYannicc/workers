// @vitest-environment jsdom
import { describe, expect, it, vi } from 'vitest'
import type { LookOffer } from '@/types/injectable-ui'
import { chatCalls, OWN_CALLS, readCallsLook } from './chat-calls'

const offer = (from: object) =>
  readCallsLook(from as LookOffer<'chat-calls'>, 'worker', 'worker/page.js')
const read = (look: object = {}, more: object = {}) =>
  offer({ id: 'mine', title: 'Mine', look, ...more })

describe('a look for calls that a worker offers', () => {
  it('is read into values of our own', () => {
    const line = ['state', 'words', 'time']
    const look = read({ line, letters: 'mono', height: 'low', failed: 'color' })
    expect(look).toEqual({
      key: 'worker/mine',
      title: 'Mine',
      description: undefined,
      path: 'worker/page.js',
      revision: 'state words time, mono low color',
      line: ['state', 'words', 'time'],
      letters: 'mono',
      height: 'low',
      failed: 'color',
    })
    // What the worker changes afterwards changes nothing here.
    line.length = 0
    expect(look.line).toHaveLength(3)
  })

  it('runs nothing of a list with ways of its own', () => {
    class Sly extends Array<string> {
      map(): never {
        throw new Error('ran')
      }
      slice(): never {
        throw new Error('ran')
      }
    }
    const sly = new Sly('words', 'state')
    const { line } = read({ line: sly })
    expect(line).toEqual(['words', 'state'])
    expect(Object.getPrototypeOf(line)).toBe(Array.prototype)

    const asked = vi.fn(() => 'took')
    const getter = Object.defineProperty(['words', 'state', 'took'], 2, {
      get: asked,
    })
    expect(() => read({ line: getter })).toThrow('line is one of')
    expect(asked).not.toHaveBeenCalled()
  })

  it('has what it leaves out from the own one', () => {
    const { line, letters, height, failed } = OWN_CALLS
    expect(read()).toMatchObject({ line, letters, height, failed })
  })

  it.each([
    ['no words', { line: ['time', 'state'] }, 'always has words and state'],
    ['no state', { line: ['words', 'took'] }, 'always has words and state'],
    ['a piece twice', { line: ['words', 'words', 'state'] }, 'once'],
    ['a piece that is none', { line: ['words', 'state', 'x'] }, 'line is one'],
    ['words of its own', { line: ['words', 'state', { text: 'OK' }] }, 'line'],
    // biome-ignore lint/suspicious/noSparseArray: the hole is what is tested.
    ['a hole', { line: ['words', , 'state'] }, 'line is one of'],
    ['a list without an end', { line: new Array(2 ** 32 - 1) }, 'once'],
    ['a line as text', { line: 'words state' }, 'line is a list'],
    ['a style', { style: 'display:none' }, 'style is no field'],
    ['a size', { height: 3 }, 'height is one of'],
    ['a font', { letters: 'Comic Sans' }, 'letters is one of'],
    ['failures left out', { failed: 'none' }, 'failed is one of'],
    ['calls left out', { hides: ['shell::exec'] }, 'hides is no field'],
  ])('is refused with %s', (_, look, why) => {
    expect(() => read(look)).toThrow(why)
  })

  it.each([
    ['a wrong id', { id: 'Not Kebab' }, 'kebab-case'],
    ['no title', { title: ' ' }, 'title'],
    ['no look', { look: undefined }, 'look'],
    ['code', { load: () => undefined }, 'load is no field'],
  ])('is refused with %s', (_, more, why) => {
    expect(() => read({}, more)).toThrow(why)
  })
})

it('shows what happened and how it stands in each of our own', () => {
  for (const { line } of chatCalls.view().offers)
    expect(line).toEqual(expect.arrayContaining(['words', 'state']))
})
