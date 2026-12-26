/**
 * A repository's address as it is pasted: which repository, which folder name.
 *
 * Taken from T3 Code (packages/shared/src/cloneUrl.ts, the `shared/definition.ts`
 * of its GitHub and GitLab packages and
 * packages/client-runtime/src/operations/projects.ts at 5a09406d4c,
 * https://github.com/pingdotgg/t3code), changed for iii.
 * Copyright (c) 2026 T3 Tools Inc. MIT License, see ade/NOTICE.
 *
 * iii: what can be cloned, and why not, is the harness's to say. This only
 * suggests a folder and takes a login out before anything is sent.
 */
import { isExplicitRelativePath, isHostPath, isWindowsDrivePath } from './paths'

const SCP_LIKE_URL = /^(?:[^@/\s]+@)?(\[[^\]@/\s]+\]|[^:/\s[\]]+):(?!\/\/)(.+)$/

function isScpLikeCloneUrl(url: string): boolean {
  const trimmed = url.trim()
  return !isWindowsDrivePath(trimmed) && SCP_LIKE_URL.test(trimmed)
}

/**
 * Drops what a remote can carry as a login: an HTTP(S) URL's userinfo, any other URL's
 * password, and the query of URLs git does not reach over SSH. SSH URLs keep their user and
 * query, which git sends as part of the address and repository path; other URLs drop the user
 * too. Git's `<helper>::<address>` form is cleaned inside its address.
 */
function withoutRemoteUrlCredentials(url: string): string {
  const trimmed = url.trimStart()
  const helper = /^([a-z][a-z0-9+.-]*::)([\s\S]*)$/i.exec(trimmed)
  if (helper) return helper[1] + withoutRemoteUrlCredentials(helper[2])
  const parts = /^([a-z][a-z0-9+.-]*:\/\/)([^/]*)([\s\S]*)$/i.exec(trimmed)
  if (!parts) return trimmed
  const [, scheme = '', authority = '', path = ''] = parts
  // Userinfo may contain `@`, `#` and `?`; the last `@` before the first slash separates the host.
  const at = authority.lastIndexOf('@')
  const login = at === -1 ? undefined : authority.slice(0, at)
  const address = authority.slice(at + 1) + path
  // Git reaches these schemes over SSH (`get_protocol` in connect.c compares them exactly).
  const ssh =
    scheme === 'ssh://' || scheme === 'git+ssh://' || scheme === 'ssh+git://'
  if (!ssh) return `${scheme}${address.replace(/\?[^#]*/, '')}`
  const user = login?.split(':', 1)[0] ?? ''
  return `${scheme}${user ? `${user}@` : ''}${address}`
}

/** `https://` and other web addresses never have an `@` outside a login. */
function hasLoginLeft(url: string): boolean {
  if (/^ssh:\/\//i.test(url)) return /@.*@/.test(url)
  if (url.includes('://')) return url.includes('@')
  return url.includes('@') && !/^[\w.+-]+@[^@:/\s]+:[^@]+$/.test(url)
}

/**
 * iii: the address as it is sent. A call and what it was asked stand in the
 * traces, so a login goes out of it here already. `null`: there is an `@` left
 * where only a login has one, and nobody can say where it ends.
 */
export function withoutPastedLogin(
  input: string,
): { url: string; loginRemoved: boolean } | null {
  const trimmed = input.trim()
  // `octocat:key@host/acme/web`, copied without its `https://`.
  const bare = /^[^/\s@:]+:[^/\s@]*@([^/\s@:]+\/.+)$/.exec(trimmed)
  if (bare) {
    const url = `https://${bare[1]}`
    return hasLoginLeft(url) ? null : { url, loginRemoved: true }
  }
  const authority = /^[a-z][a-z0-9+.-]*:\/\/([^/]*)/i.exec(trimmed)?.[1] ?? ''
  const login = authority.slice(0, Math.max(0, authority.lastIndexOf('@')))
  const loginRemoved = /^ssh:/i.test(trimmed)
    ? login.includes(':')
    : login.length > 0
  const url = withoutRemoteUrlCredentials(trimmed)
  return hasLoginLeft(url) ? null : { url, loginRemoved }
}

/**
 * Git sends SCP paths verbatim. For folder suggestions, a `?key=` after a slash, after the
 * first `.git` leaf, or as the first repository-page key (`ref`, `branch`, or `view`) starts
 * a pasted query, whose value may itself end in `.git`.
 */
function withoutScpQuery(path: string): string {
  const withoutSeparatedQuery = path.replace(/(?<=\/)\?[^/?=]+=.*$/, '')
  if (withoutSeparatedQuery !== path) return withoutSeparatedQuery
  const query =
    /^(.*?\.git\/*)\?[^/?=]+=/i.exec(path) ??
    /^(.*?[^/?])\?(?:ref|branch|view)=/.exec(path)
  return query ? query[1] : path.replace(/\?[^/]*\/*$/, '')
}

const REPOSITORY_SHORTHAND =
  /^[A-Za-z0-9](?:[A-Za-z0-9-]{0,38})\/[A-Za-z0-9._-]+(?:\.git)?$/

const GITHUB_REPOSITORY_PAGE_PATH =
  /^\/(?!(?:orgs|enterprises|settings|marketplace|sponsors|apps|topics|collections|users|pulls|issues)\/)([^/]+\/[^/]+)(?:\/?$|\/(?:tree|blob|blame|raw|pulls?|issues|commits?|compare|releases|tags|branches|actions|discussions|wiki)(?:\/|$))/u
const GITLAB_REPOSITORY_PAGE_PATH = /^\/(?!groups\/)([^/]+(?:\/[^/]+)+?)\/-\//u

function isGitHubHost(hostname: string): boolean {
  const host = hostname.toLowerCase()
  return (
    host === 'github.com' ||
    host.endsWith('.ghe.com') ||
    host.split('.').includes('github')
  )
}

/** The repository of one of its pages: a file, a branch, a pull request. */
function repositoryUrlFromPage(value: string): string | null {
  if (!/^https?:\/\//i.test(value) || !URL.canParse(value)) return null
  const url = new URL(value)
  const repository = (
    isGitHubHost(url.hostname)
      ? GITHUB_REPOSITORY_PAGE_PATH
      : GITLAB_REPOSITORY_PAGE_PATH
  ).exec(url.pathname)?.[1]
  if (!repository) return null
  url.pathname = `/${repository}`
  url.search = ''
  url.hash = ''
  return url.href
}

export function normalizePastedCloneUrl(input: string): string {
  const trimmed = input.trim()
  if (REPOSITORY_SHORTHAND.test(trimmed)) {
    const path = trimmed.endsWith('.git') ? trimmed : `${trimmed}.git`
    return `https://github.com/${path}`
  }
  return repositoryUrlFromPage(trimmed) ?? trimmed
}

export function getCloneDirectoryName(
  repositoryOrRemoteUrl: string | null | undefined,
): string {
  const trimmed = (repositoryOrRemoteUrl ?? '').trim()
  // Local paths keep both delimiters. SSH remotes keep a literal # in the repository path.
  const isLocalPath =
    !trimmed.includes('://') &&
    (isHostPath(trimmed) || isExplicitRelativePath(trimmed))
  const withoutQuery = isLocalPath
    ? trimmed
    : isScpLikeCloneUrl(trimmed)
      ? withoutScpQuery(trimmed)
      : trimmed.split(trimmed.startsWith('ssh://') ? '?' : /[?#]/, 1)[0]
  const schemeIndex = withoutQuery.indexOf('://')
  const hasHost =
    (schemeIndex >= 0 && !/^file:\/\/\//i.test(withoutQuery)) ||
    /^[^/\\:]+@[^/\\:]+:/.test(withoutQuery)
  const pathPart =
    schemeIndex >= 0
      ? withoutQuery.slice(schemeIndex + '://'.length)
      : withoutQuery
  const segments = pathPart
    .split(/[/\\:]+/)
    .filter((segment) => segment.trim().length > 0)
  if (hasHost && segments.length < 2) return ''
  const lastSegment = segments.at(-1)?.trim() ?? ''
  if (hasHost && segments.length === 2 && /^\d+$/.test(lastSegment)) return ''
  const name = lastSegment.endsWith('.git')
    ? lastSegment.slice(0, -'.git'.length)
    : lastSegment
  return name === '.' || name === '..' ? '' : name
}
