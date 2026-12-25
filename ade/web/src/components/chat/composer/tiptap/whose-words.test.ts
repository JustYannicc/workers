import { expect, it } from 'vitest'
import {
  ALL_TYPED,
  type ChangedBy,
  carryOn,
  difference,
  type Owners,
} from './whose-words'

/** A draft that is changed step by step. */
function draft() {
  let text = ''
  let owners: Owners = ALL_TYPED
  return {
    becomes(next: string, by: ChangedBy = 'edit') {
      owners = carryOn(owners, text, next, difference(text, next), by)
      text = next
      return this
    },
    spoken: () => owners.spoken.map(({ start, end }) => text.slice(start, end)),
    foreign: () =>
      owners.foreign.map(({ start, end }) => text.slice(start, end)),
  }
}
const heard = { heard: 'what was heard' }

it('keeps dictated words dictated while others are written around them', () => {
  const it = draft().becomes('babysit it', heard).becomes('babysit it now')
  expect(it.becomes('so babysit it now').spoken()).toEqual(['babysit it'])
})

it('takes a word changed by hand for typed, and only that one', () => {
  const it = draft().becomes('keep an aye on it', heard)
  expect(it.becomes('keep an eye on it').spoken()).toEqual([
    'keep an ',
    ' on it',
  ])
})

it('knows words joined by hand as typed', () => {
  const it = draft().becomes('now baby sit it', heard)
  expect(it.becomes('now babysit it').spoken()).toEqual(['now ', ' it'])
})

it('leaves the last word dictated when a space or comma follows', () => {
  const it = draft().becomes('do babysit', heard).becomes('do babysit ')
  expect(it.spoken()).toEqual(['do babysit'])
})

it('knows dictated words again when an undo brings them back', () => {
  const it = draft().becomes('see it, ').becomes('see it, babysit it', heard)
  it.becomes('')
  expect(it.spoken()).toEqual([])
  expect(it.becomes('see it, babysit it', 'undo').spoken()).toEqual([
    'babysit it',
  ])
})

it('gives dictated words in the middle of a paste to the person', () => {
  const it = draft()
    .becomes('one two', 'insert')
    .becomes('one, babysit, two', heard)
  expect(it.foreign()).toEqual(['one', ' two'])
  expect(it.spoken()).toEqual([', babysit,'])
})
