import { describe, expect, it } from 'vitest'
import {
  getCloneDirectoryName,
  normalizePastedCloneUrl,
  withoutPastedLogin,
} from './clone-url'

describe('a pasted address', () => {
  it.each([
    ['acme/web', 'https://github.com/acme/web.git', 'web'],
    ['https://github.com/acme/web', 'https://github.com/acme/web', 'web'],
    [
      'https://github.com/acme/web/blob/main/a.ts#L3',
      'https://github.com/acme/web',
      'web',
    ],
    [
      'https://git.example.com/a/b/web/-/merge_requests/4',
      'https://git.example.com/a/b/web',
      'web',
    ],
    ['git@example.com:acme/web.git', 'git@example.com:acme/web.git', 'web'],
    [
      'ssh://git@example.com:22/acme/web.git',
      'ssh://git@example.com:22/acme/web.git',
      'web',
    ],
  ])('%s is a repository', (input, url, folder) => {
    expect(normalizePastedCloneUrl(input)).toBe(url)
    expect(getCloneDirectoryName(url)).toBe(folder)
  })

  it.each([
    ['https://ada:key@example.com/a/b', 'https://example.com/a/b', true],
    ['https://key@example.com/a/b', 'https://example.com/a/b', true],
    ['ada:key@example.com/a/b', 'https://example.com/a/b', true],
    ['ssh://git:key@example.com/a/b', 'ssh://git@example.com/a/b', true],
    ['ssh://git@example.com/a/b', 'ssh://git@example.com/a/b', false],
    ['git@example.com:a/b', 'git@example.com:a/b', false],
    ['https://example.com/a/b?token=key', 'https://example.com/a/b', false],
  ])('%s goes without its login', (input, url, loginRemoved) => {
    expect(withoutPastedLogin(input)).toEqual({ url, loginRemoved })
  })

  it.each([
    'https://ada:k/ey@example.com/a/b',
    'ada:k/ey@example.com/a/b',
    'ada:k@ey@example.com:a/b',
  ])('%s goes nowhere', (input) => {
    expect(withoutPastedLogin(input)).toBeNull()
  })
})
