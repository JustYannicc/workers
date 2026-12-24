import { expect, it } from 'vitest'
import { chatBranch } from './chat-git'

const workingDir = '/work/shop'
const branchOf = (git: unknown) =>
  chatBranch({ workingDir, sessionMetadata: { git } })

it('is the branch of the folder the chat works in', () => {
  const git = { folder: workingDir, root: '/work', branch: 'fix/till' }
  expect(branchOf(git)).toBe('fix/till')
  // Read before the chat moved to another folder.
  expect(branchOf({ ...git, folder: '/work/site' })).toBeNull()
  expect(chatBranch({ workingDir: null, sessionMetadata: { git } })).toBeNull()
})

it('is none without one, whatever else is written there', () => {
  for (const git of [undefined, null, 'main', [], {}, { folder: workingDir }])
    expect(branchOf(git)).toBeNull()
  for (const branch of ['', ' ', 7, null])
    expect(branchOf({ folder: workingDir, branch })).toBeNull()
  expect(chatBranch({ workingDir })).toBeNull()
})
