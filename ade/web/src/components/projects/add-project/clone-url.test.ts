import { describe, expect, it } from 'vitest'
import {
  getCloneDirectoryName,
  normalizePastedCloneUrl,
  repositoryNameIn,
  repositorySearchText,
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
    [
      'https://github.com/acme/web/blob/main/packages/@acme/ui/a.ts',
      'https://github.com/acme/web',
      false,
    ],
    [
      'https://ada:key@github.com/acme/web/tree/main/@acme/ui',
      'https://github.com/acme/web',
      true,
    ],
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

describe('a service', () => {
  it.each([
    ['github', 'acme/web', 'acme/web'],
    ['github', 'https://github.com/acme/web', 'acme/web'],
    ['github', 'https://github.com/acme/web/issues/3', 'acme/web'],
    ['github', 'git@github.com:acme/web.git', 'acme/web'],
    ['github', 'github.com/acme/web', 'acme/web'],
    ['github', 'https://example.com/acme/web', null],
    ['gitlab', 'https://git.example.com/a/b/web/-/tree/main', 'a/b/web'],
  ])('%s is asked for %s by its name', (source, input, name) => {
    expect(repositoryNameIn(source, input)).toBe(name)
  })

  it.each([
    ['web shop', 'web shop'],
    ['acme/web', 'acme/web'],
    ['https://github.com/acme/web', 'acme/web'],
    ['https://ada:key@github.com/acme/web', 'acme/web'],
    ['https://ada:key', null],
    ['https://ada:k/ey@github.com/acme/web', null],
    ['ada:key', null],
    ['ada:k/ey', null],
    ['ada@example', null],
    ['https://', null],
  ])('%s is searched for as words, not addresses', (input, words) => {
    expect(repositorySearchText('github', input)).toBe(words)
    expect(repositorySearchText('gitlab', input)).toBe(words)
  })
})
