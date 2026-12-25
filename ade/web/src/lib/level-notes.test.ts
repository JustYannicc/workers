import { expect, it } from 'vitest'
import { isTakenOver, levelNote } from './level-notes'
import { parseOptionDescriptors } from './option-descriptors'

it('knows a level that goes on by itself from what the agent says of it', () => {
  expect(levelNote('persistent')).toBeDefined()
  expect(isTakenOver('for-days')).toBe(true)
  parseOptionDescriptors([
    {
      id: 'effort',
      type: 'select',
      options: [{ id: 'high' }, { id: 'for-days', keeps_going: true }],
    },
  ])
  expect(levelNote('for-days')).toBe(levelNote('persistent'))
  expect(isTakenOver('for-days')).toBe(false)
  expect(isTakenOver('high')).toBe(true)
})
