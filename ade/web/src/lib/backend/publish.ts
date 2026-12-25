/**
 * Commit, push and open a pull request as one action of the ide worker
 * (`shell::scm::*`). It goes on without this page.
 */
import { getIiiClient } from '@/lib/iii-client'

export const NEXT_FUNCTION_ID = 'shell::scm::next'
export const PUBLISH_FUNCTION_ID = 'shell::scm::publish'
export const PUBLISH_STATUS_FUNCTION_ID = 'shell::scm::publish-status'
export const PUBLISH_CHANGED_FUNCTION_ID = 'shell::scm::on-publish-changed'
const READ_TIMEOUT_MS = 30_000
const PULL_TIMEOUT_MS = 120_000

export type NextStep =
  | 'commit_push_open'
  | 'commit_push'
  | 'commit'
  | 'push_open'
  | 'push'
  | 'open'
  | 'pull'
  | 'none'

/** The stops a person can say yes to. */
export type Allow =
  | 'default_branch'
  | 'sensitive_files'
  | 'new_address'
  | 'others_commits'
  | 'unexpected_files'

export interface Stop {
  /** One of `Allow`, or `diverged`, `changed_meanwhile`, `hook_failed`… */
  code: string
  message: string
  files?: string[]
  address?: string
  people?: string[]
  /** The last lines a hook printed. */
  output?: string
}

export interface PublishNext {
  root: string
  /** Absent when no branch is checked out. */
  branch?: string
  head?: string
  default_branch?: string
  remote?: { name: string; address: string; host?: string; scope?: string }
  opens_into?: { scope?: string; branch?: string }
  /** Where a new branch would go, when that is another address. */
  new_branch_address?: string
  /** Where its pull request would go, when that is another place. */
  new_branch_opens_into?: PublishNext['opens_into']
  ahead: number
  behind: number
  changes: {
    count: number
    /** The first 200. */
    files: string[]
    added: number
    removed: number
    fingerprint: string
  }
  next: NextStep
  stops: Stop[]
}

export type PublishStep =
  | 'check'
  | 'write'
  | 'branch'
  | 'commit'
  | 'push'
  | 'open'

export interface PublishStatus {
  id: string
  path: string
  branch?: string
  state: 'running' | 'done' | 'stopped' | 'failed'
  /** What it does now, or did last. */
  step: PublishStep
  commit?: { id: string; subject: string }
  pushed?: { remote: string; address: string; branch: string; commit: string }
  open?: 'created' | 'existing' | 'unsupported'
  pull_request?: { number: number; url: string; title: string; state: string }
  /** The host's own page for a new one, where no worker can open it. */
  open_at?: string
  stop?: Stop
  session_id?: string
  started_at_ms: number
  ended_at_ms?: number
}

export interface PublishRequest {
  path: string
  /** What the person saw when they said yes. */
  seen: {
    branch?: string
    head?: string
    fingerprint: string
    address?: string
    /** Where the pull request goes. */
    opens_into?: PublishNext['opens_into']
  }
  /** Only these, though more may be left to do by then. */
  steps: ('commit' | 'push' | 'open')[]
  files?: string[]
  message?: string
  title?: string
  body?: string
  /** Empty: named after the changes. */
  new_branch?: string
  allow?: Allow[]
  session_id: string
  fallback_model?: string
}

export async function readNext(path: string): Promise<PublishNext> {
  const client = await getIiiClient()
  return client.call(NEXT_FUNCTION_ID, { path }, { timeoutMs: READ_TIMEOUT_MS })
}

export async function startPublish(request: PublishRequest): Promise<void> {
  const client = await getIiiClient()
  await client.call(
    PUBLISH_FUNCTION_ID,
    { ...request },
    { timeoutMs: READ_TIMEOUT_MS },
  )
}

/** The checkout's last run; null when it had none. */
export async function readPublishStatus(
  path: string,
): Promise<PublishStatus | null> {
  const client = await getIiiClient()
  return client.call(
    PUBLISH_STATUS_FUNCTION_ID,
    { path },
    { timeoutMs: READ_TIMEOUT_MS },
  )
}

/** Take the remote's commits when that is all there is to do, else throw. */
export async function pullFastForward(path: string): Promise<void> {
  const client = await getIiiClient()
  const out = await client.call<{
    exit_code: number | null
    stdout?: string
    stderr?: string
  }>(
    'shell::exec',
    {
      command: 'git',
      args: ['pull', '--ff-only'],
      cwd: path,
      timeout_ms: PULL_TIMEOUT_MS,
    },
    { timeoutMs: PULL_TIMEOUT_MS + READ_TIMEOUT_MS },
  )
  if (out.exit_code === 0) return
  const said = (out.stderr?.trim() || out.stdout?.trim()) ?? ''
  // An address can hold a sign-in.
  throw new Error(said.replace(/\/\/[^\s/@]+@/g, '//') || 'git pull failed.')
}
