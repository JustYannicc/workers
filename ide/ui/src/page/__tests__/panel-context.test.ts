import { describe, expect, it } from 'vitest'
import { contextFilePath, deliverContextFile, parseShellPanelContext } from '../panel-context'

it('keeps a captured file pending until its folder is ready', () => {
  const states: boolean[] = []
  let finish!: () => void
  const captured = deliverContextFile((delivered) => {
    finish = delivered
    return true
  }, (waiting) => states.push(waiting))
  expect(captured).toBe(true)
  expect(states).toEqual([true])
  finish()
  finish()
  expect(states).toEqual([true, false])
})

it('releasing an older file leaves its replacement pending', () => {
  const waiting = new Set<string>()
  const capture = (path: string) => {
    let release!: () => void
    deliverContextFile(
      (delivered) => {
        release = delivered
        return true
      },
      (pending) => {
        if (pending) waiting.add(path)
        else waiting.delete(path)
      },
    )
    return release
  }
  const first = capture('first')
  first()
  const second = capture('second')
  first()
  expect([...waiting]).toEqual(['second'])
  second()
  expect(waiting.size).toBe(0)
})

describe('parseShellPanelContext', () => {
  it('accepts file and exact-diff events', () => {
    expect(parseShellPanelContext({ type: 'file', path: '/repo/a.ts' })).toEqual(
      { type: 'file', path: '/repo/a.ts' },
    )
    expect(
      parseShellPanelContext({
        type: 'change-diff',
        changeId: 'snapshot-1',
        path: '/repo/a.ts',
        canViewFile: true,
      }),
    ).toEqual({
      type: 'change-diff',
      changeId: 'snapshot-1',
      path: '/repo/a.ts',
      canViewFile: true,
    })
  })

  it('carries a line window when the reference names one', () => {
    expect(parseShellPanelContext({ type: 'file', path: '/repo/a.ts', line: 12, endLine: 40 })).toEqual({
      type: 'file',
      path: '/repo/a.ts',
      line: 12,
      endLine: 40,
    })
    expect(parseShellPanelContext({ type: 'file', path: 'a.ts', line: 7 })).toEqual({ type: 'file', path: 'a.ts', line: 7 })
    // An end before the start, a zero, or a stray end without a start is dropped, not fatal.
    expect(parseShellPanelContext({ type: 'file', path: 'a.ts', line: 9, endLine: 3 })).toEqual({ type: 'file', path: 'a.ts', line: 9 })
    expect(parseShellPanelContext({ type: 'file', path: 'a.ts', line: 0 })).toEqual({ type: 'file', path: 'a.ts' })
    expect(parseShellPanelContext({ type: 'file', path: 'a.ts', endLine: 3 })).toEqual({ type: 'file', path: 'a.ts' })
  })

  it('shows a folder', () => {
    expect(parseShellPanelContext({ type: 'folder', path: '/repo/src' })).toEqual({ type: 'folder', path: '/repo/src' })
    expect(parseShellPanelContext({ type: 'folder', path: '' })).toBeNull()
  })

  it('carries a path in the home folder beside the one for want of it', () => {
    const file = { type: 'file', path: '/repo/~/a.md', homePath: '~/a.md' }
    expect(parseShellPanelContext(file)).toEqual(file)
    for (const homePath of ['/etc/a.md', '~ada/a.md', '~', 7]) {
      expect(parseShellPanelContext({ ...file, homePath })).toEqual({ type: 'file', path: '/repo/~/a.md' })
    }
  })

  it('opens the file in the home folder, or none when that is not known', () => {
    const file = { type: 'file', path: '/repo/~/a.md', homePath: '~/a.md' } as const
    expect(contextFilePath(file, '/home/ada')).toBe('/home/ada/a.md')
    // Not `path`: that is another file, for an IDE that reads only `path`.
    expect(contextFilePath(file, null)).toBeNull()
    expect(contextFilePath({ type: 'file', path: '/repo/a.md' }, null)).toBe('/repo/a.md')
  })

  it('rejects malformed or worker-foreign context', () => {
    expect(parseShellPanelContext(null)).toBeNull()
    expect(parseShellPanelContext({ type: 'file', path: '' })).toBeNull()
    expect(
      parseShellPanelContext({ type: 'change-diff', path: '/repo/a.ts' }),
    ).toBeNull()
    expect(parseShellPanelContext({ type: 'screenshot', path: '/x' })).toBeNull()
  })
  it('accepts columns only with a valid safe line number', () => {
    expect(parseShellPanelContext({ type: 'file', path: 'a.ts', line: 2, column: 3 })).toEqual({ type: 'file', path: 'a.ts', line: 2, column: 3 })
    expect(parseShellPanelContext({ type: 'file', path: 'a.ts', line: 1e30, column: 3 })).toEqual({ type: 'file', path: 'a.ts' })
    expect(parseShellPanelContext({ type: 'file', path: 'a.ts', line: 2, column: 0 })).toEqual({ type: 'file', path: 'a.ts', line: 2 })
  })
  it('opens the New worker dialog on request', () => {
    expect(parseShellPanelContext({ type: 'new-worker' })).toEqual({ type: 'new-worker' })
  })
  it('opens source control on a folder, and only with one', () => {
    expect(parseShellPanelContext({ type: 'source-control', cwd: '/repo' })).toEqual({ type: 'source-control', cwd: '/repo' })
    expect(parseShellPanelContext({ type: 'source-control', cwd: '' })).toBeNull()
    expect(parseShellPanelContext({ type: 'source-control' })).toBeNull()
  })
  it('opens a commit on a folder and a sha, and only with both', () => {
    expect(parseShellPanelContext({ type: 'commit', cwd: '/repo', sha: 'abc1234' })).toEqual({ type: 'commit', cwd: '/repo', sha: 'abc1234' })
    expect(parseShellPanelContext({ type: 'commit', cwd: '/repo', sha: '--oops' })).toBeNull()
    expect(parseShellPanelContext({ type: 'commit', cwd: '', sha: 'abc1234' })).toBeNull()
    expect(parseShellPanelContext({ type: 'commit', cwd: '/repo' })).toBeNull()
  })
})
