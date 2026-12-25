import { expect, it } from 'vitest'
import { phraseRows, phrasesIn, savedPhrases, withPhrases } from './phrases-model'

it('reads what is in a field', () => {
  expect(phrasesIn(' babysit,  keep an  eye on,, babysit ')).toEqual(['babysit', 'keep an eye on'])
  expect(phrasesIn(' , ')).toEqual([])
})

it('keeps the other skills, and drops the setting once nothing is left', () => {
  const saved = { a: ['x y'], b: [] }
  expect(withPhrases(saved, 'a', null)).toEqual({ b: [] })
  expect(withPhrases(saved, 'b', ['watch'])).toEqual({ a: ['x y'], b: ['watch'] })
  expect(withPhrases({ a: ['x y'] }, 'a', null)).toBeUndefined()
  expect(savedPhrases({ a: ['x', 7], b: 'x' })).toEqual({ a: ['x'] })
  expect(savedPhrases(null)).toEqual({})
})

it('shows skills with phrases, those that are off, and one just added', () => {
  const skills = [
    { id: 'quiet', title: 'Quiet' },
    { id: 'kit/pr', title: 'Babysit PR', phrases: ['babysit'], phrases_by: 'skill' as const },
    { id: 'mine', title: 'Mine', phrases: ['watch'], phrases_by: 'person' as const },
    { id: 'new', title: 'New' },
  ]
  const rows = phraseRows(skills, { mine: ['watch'], gone: [] }, ['new'])
  expect(rows).toEqual([
    { id: 'kit/pr', title: 'Babysit PR', own: null, inFile: ['babysit'] },
    { id: 'gone', title: 'gone', own: [], inFile: [] },
    { id: 'mine', title: 'Mine', own: ['watch'], inFile: [] },
    { id: 'new', title: 'New', own: null, inFile: [] },
  ])
})
