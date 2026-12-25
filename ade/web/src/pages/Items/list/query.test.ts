import { describe, expect, it } from 'vitest'
import { parseQuery, withoutTyped } from './query'

describe('what somebody types into the search', () => {
  it('reads filters out of the words around them', () => {
    expect(
      parseQuery('tide label:bug -label:later author:@bo draft:false table'),
    ).toEqual({
      text: 'tide table',
      filters: {
        labels: ['bug'],
        not_labels: ['later'],
        author: 'bo',
        draft: false,
      },
      dropped: [],
    })
  })

  it('takes both spellings, and turns a draft around with a minus', () => {
    expect(
      parseQuery('is:draft review:changes-requested status:failure').filters,
    ).toEqual({ draft: true, review: 'changes_requested', checks: 'failed' })
    expect(parseQuery('-is:draft').filters).toEqual({ draft: false })
  })

  it('asks for mine instead of a person called "me"', () => {
    expect(parseQuery('author:me')).toMatchObject({
      mine: 'author',
      filters: {},
    })
    expect(parseQuery('review-requested:@me').mine).toBe('review')
  })

  it('keeps quoted words together', () => {
    expect(parseQuery('label:"good first issue" "low tide"')).toMatchObject({
      text: 'low tide',
      filters: { labels: ['good first issue'] },
    })
  })

  it('reads any other name with a colon as a label, but no address', () => {
    expect(parseQuery('area:harbor').filters).toEqual({
      labels: ['area:harbor'],
    })
    expect(parseQuery('https://git.example.com/a/b/pull/1')).toMatchObject({
      text: 'https://git.example.com/a/b/pull/1',
      filters: {},
    })
  })

  it('names what it can’t apply', () => {
    expect(
      parseQuery(
        'milestone:v2 label:a,b -review:approved author:bo author:ida is:pr',
      ),
    ).toEqual({
      text: '',
      filters: { author: 'bo' },
      dropped: ['milestone:v2', 'label:a,b', '-review:approved', 'author:ida'],
    })
  })

  it('takes one typed filter out and leaves the rest as it was', () => {
    expect(withoutTyped('tide author:bo  draft:true "low', 'author')).toBe(
      'tide draft:true "low',
    )
    expect(withoutTyped('author:me tide', 'mine')).toBe('tide')
  })
})
