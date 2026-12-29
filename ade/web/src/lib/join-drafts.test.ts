import { expect, it } from 'vitest'
import type { Attachment } from '@/types/chat'
import { joinDrafts } from './join-drafts'

it.each([
  ['nothing written here', 'one', 'one', 'one, two', 'one, two'],
  ['sent or emptied here', 'one', '', 'one, two', 'one, two'],
  ['no words there, only a file', 'one', 'one', '', 'one'],
  ['nothing written there', 'one', 'one!', 'one', 'one!'],
  ['the same words on both sides', '', 'plums', 'plums', 'plums'],
  ['theirs goes on from ours', '', 'one', 'one, two', 'one, two'],
  ['ours goes on from theirs', '', 'one, two', 'one', 'one, two'],
  ['both went on', 'one', 'one!', 'one, two', 'one, two!'],
  ['both began', '', 'pears', 'plums', 'plums\n\npears'],
  ['both rewrote it', 'one', 'three', 'two', 'two\n\nthree'],
])('joins two texts: %s', (_, before, here, there, joined) => {
  const draft = (text: string) => ({ text, files: [] })
  expect(joinDrafts(draft(before), draft(here), draft(there)).text).toBe(joined)
})

it('joins the files, those not stored yet as well', () => {
  const file = (id: string, stored = true): Attachment => ({
    id,
    name: id,
    size: 1,
    type: 'text/plain',
    ...(stored ? { attachmentId: id } : {}),
  })
  const joined = joinDrafts(
    { text: '', files: ['both', 'removed here', 'removed there'] },
    {
      text: '',
      files: [
        file('both'),
        file('removed there'),
        file('new here'),
        file('up', false),
      ],
    },
    {
      text: '',
      files: [file('both'), file('removed here'), file('new there')],
    },
  )
  expect(joined.files.map((a) => a.id)).toEqual([
    'both',
    'new there',
    'new here',
    'up',
  ])
})

it.each([
  // before, here, there, then where ours (at 4) and theirs (at 2) stand.
  ['one below the other', '', 'our file', 'a file', [2, 12]],
  ['our end behind theirs', 'our', 'our file', 'a file', [2, 7]],
  ['theirs has our words', '', 'our file', 'our file, too', [2, 4]],
  ['ours has their words', '', 'our file, too', 'our file', [2, 4]],
])(
  'keeps each file at its place in the words: %s',
  (_, before, here, there, at) => {
    const file = (id: string, offset: number): Attachment => ({
      id,
      name: id,
      size: 1,
      type: 'text/plain',
      attachmentId: id,
      offset,
    })
    const joined = joinDrafts(
      { text: before, files: [] },
      { text: here, files: [file('ours', 4)] },
      { text: there, files: [file('theirs', 2)] },
    )
    expect(joined.files.map((a) => a.offset)).toEqual(at)
  },
)

it('leaves a file that both have where it stands in the text that is kept', () => {
  const file = (id: string, offset?: number): Attachment => ({
    id,
    name: id,
    size: 1,
    type: 'text/plain',
    attachmentId: id,
    offset,
  })
  // Typed here in the middle; over there somebody only added a file.
  const joined = joinDrafts(
    { text: 'look at', files: ['shot'] },
    { text: 'look, at', files: [file('shot', 8)] },
    { text: 'look at', files: [file('shot', 7), file('new')] },
  )
  expect(joined).toEqual({
    text: 'look, at',
    files: [file('shot', 8), file('new')],
  })
})
