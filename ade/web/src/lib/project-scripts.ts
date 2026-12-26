/**
 * A project's scripts (`harness::projects::*`, the record's `scripts`): the
 * list as the dialog edits it, and the folders a script runs with.
 *
 * The harness only keeps the list. A script's command is the person's own and
 * runs with the IDE worker's rights; it gets the project's folder and the
 * worktree's as environment variables, never as text inside the command.
 *
 * Only the record is ever run, never a file in a repository, and only after a
 * person has seen the command and said yes: by typing it into the dialog, or
 * when the script is about to run. The harness keeps that answer for the
 * command as it is (`confirmed` on each script); a changed one asks again.
 */
import {
  type ChatProject,
  NO_PROJECT,
  normalizeFolder,
  projectOf,
} from '@/lib/backend/projects'
import { isFunctionNotFound } from '@/lib/errors'
import { getIiiClient } from '@/lib/iii-client'
import type { Conversation } from '@/types/chat'

/** The harness's limits (`project_worktrees.rs`). */
export const PROJECT_SCRIPTS_MAX = 50
const CONFIRM_AGAIN_MS = 3_000
const CONFIRM_SCRIPTS_FUNCTION_ID = 'harness::projects::confirm-scripts'
export const SCRIPT_NAME_MAX = 60
export const SCRIPT_COMMAND_MAX = 4096

/**
 * The folder of the project's own checkout. Not `III_PROJECT_ROOT`: an iii
 * engine reads that one as its own project's folder and writes there.
 */
export const PROJECT_DIR_ENV = 'III_PROJECT_DIR'
/**
 * The checkout the script runs in: the worktree, or the main one for a chat
 * in no worktree. Always set, so that no path in a script starts at `/`.
 */
export const WORKTREE_DIR_ENV = 'III_WORKTREE_DIR'

export interface ProjectScript {
  id: string
  name: string
  command: string
  /** Runs in each worktree made for a new chat; one script at most. */
  on_worktree_create?: boolean
  /** With it: the new chat's first message goes out after the script. */
  wait?: boolean
  /** A person said yes to this command: the harness's word, never sent. */
  confirmed?: boolean
  /** Runs in a chat's worktree when the chat is archived; one script at most.
      The harness runs it. */
  on_done?: boolean
  /** What the dialog doesn't show (`icon`, later ones) is kept. */
  [field: string]: unknown
}

export function parseProjectScripts(raw: unknown): ProjectScript[] {
  if (!Array.isArray(raw)) return []
  return raw.filter(
    (script): script is ProjectScript =>
      script !== null &&
      typeof script === 'object' &&
      typeof script.id === 'string' &&
      typeof script.name === 'string' &&
      typeof script.command === 'string',
  )
}

/** Said yes to on this page, for a list that was read before. */
const confirmed = new Set<string>()
const keyOf = (projectId: string, script: ScriptCommand) =>
  JSON.stringify([projectId, script.id, ...termsOf(script)])

type ScriptCommand = Pick<
  ProjectScript,
  'id' | 'command' | 'on_worktree_create' | 'on_done'
>

/** What a yes is about: the command, and when it runs by itself. */
const termsOf = (script: ScriptCommand) => [
  script.command,
  script.on_worktree_create === true,
  script.on_done === true,
]

export function isConfirmed(projectId: string, script: ProjectScript): boolean {
  return script.confirmed === true || confirmed.has(keyOf(projectId, script))
}

/**
 * The person said yes to these commands. A harness that cannot keep that is
 * asked for nothing else: the next page asks the person again.
 */
export async function confirmScripts(
  projectId: string,
  scripts: readonly ScriptCommand[],
): Promise<void> {
  if (scripts.length === 0) return
  for (const script of scripts) confirmed.add(keyOf(projectId, script))
  const payload = {
    project_id: projectId,
    scripts: scripts.map(({ id, command, on_worktree_create, on_done }) => ({
      id,
      command,
      ...(on_worktree_create ? { on_worktree_create } : {}),
      ...(on_done ? { on_done } : {}),
    })),
  }
  const send = async () => {
    const client = await getIiiClient()
    await client.call(CONFIRM_SCRIPTS_FUNCTION_ID, payload)
  }
  try {
    await send()
  } catch (err) {
    if (isFunctionNotFound(err)) return
    // Right after a reconnect the engine may not know yet that this is a page.
    await new Promise((resolve) => setTimeout(resolve, CONFIRM_AGAIN_MS))
    // Known here until the page goes, whatever comes of it.
    await send().catch(() => undefined)
  }
}

/**
 * What the person said yes to by setting it in the dialog: a command they
 * typed, and a time to run by itself they turned on. One that lost its time,
 * also to another script, only keeps a yes it had.
 */
export function typedScripts(
  before: readonly ProjectScript[],
  sent: readonly ProjectScript[],
): ProjectScript[] {
  return sent.filter((script) => {
    const was = before.find(({ id }) => id === script.id)
    if (was?.command !== script.command) return true
    const [, ...times] = termsOf(script)
    const [, ...timesBefore] = termsOf(was)
    const changed = times.filter((time, at) => time !== timesBefore[at])
    return changed.includes(true) || (changed.length > 0 && was.confirmed)
  })
}

export function newProjectScript(): ProjectScript {
  return {
    id: `script-${crypto.randomUUID().slice(0, 8)}`,
    name: '',
    command: '',
  }
}

/** The script that runs in each new worktree. */
export function setupScriptOf(
  scripts: readonly ProjectScript[],
): ProjectScript | null {
  return scripts.find((script) => script.on_worktree_create === true) ?? null
}

/** Run `id` in each new worktree, in place of the one that did, or no longer. */
export function withSetupScript(
  scripts: readonly ProjectScript[],
  id: string,
  on: boolean,
): ProjectScript[] {
  return scripts.map((script) => {
    if (script.id === id && on) return { ...script, on_worktree_create: true }
    if (script.id !== id && !script.on_worktree_create) return script
    const { on_worktree_create: _run, wait: _wait, ...rest } = script
    return rest as ProjectScript
  })
}

/** Run `id` when a chat is archived, in place of the one that did, or no longer. */
export function withDoneScript(
  scripts: readonly ProjectScript[],
  id: string,
  on: boolean,
): ProjectScript[] {
  return scripts.map((script) => {
    if (script.id === id && on) return { ...script, on_done: true }
    const { on_done: _run, ...rest } = script
    return script.on_done ? (rest as ProjectScript) : script
  })
}

/** The list as it is sent: trimmed, without the rows nothing was typed in. */
export function sentProjectScripts(
  scripts: readonly ProjectScript[],
): ProjectScript[] {
  return scripts
    .map((script) => ({
      ...script,
      name: script.name.trim(),
      command: script.command.trim(),
    }))
    .filter((script) => script.name || script.command)
}

/** What the harness would refuse, said before it is asked. */
export function projectScriptsError(
  sent: readonly ProjectScript[],
): string | undefined {
  return sent.some((script) => !script.name || !script.command)
    ? 'Each script needs a name and a command'
    : undefined
}

/** The project a chat belongs to: its own mark, else its folder's. */
export function projectOfChat<P extends Pick<ChatProject, 'id' | 'folders'>>(
  chat: Pick<Conversation, 'projectId' | 'workingDir'>,
  projects: readonly P[],
): P | null {
  if (chat.projectId === NO_PROJECT) return null
  if (chat.projectId)
    return projects.find((project) => project.id === chat.projectId) ?? null
  return projectOf(chat.workingDir, projects)
}

/** Where a script runs, and the folders it is told. */
export interface ScriptPlace {
  cwd: string
  env: Record<string, string>
}

interface Checkout {
  /** The checkout a folder is in: a worktree, or the main one. */
  top: string
  /** The repository's main checkout. */
  main: string
  /** The folder below `top`, with its slash; empty for `top` itself. */
  sub: string
}

/** The checkouts around `dir`; null in no git repository, or without git. */
async function checkoutOf(dir: string): Promise<Checkout | null> {
  const client = await getIiiClient()
  const read = await client
    .call<{ exit_code: number | null; stdout: string }>('shell::exec', {
      command: 'git',
      args: [
        'rev-parse',
        '--path-format=absolute',
        '--show-toplevel',
        '--git-common-dir',
        '--show-prefix',
      ],
      cwd: dir,
      timeout_ms: 15_000,
    })
    .catch(() => null)
  const [top, common, prefix = ''] = read?.stdout.split('\n') ?? []
  if (read?.exit_code !== 0 || !top || !common) return null
  const sub = prefix && `/${prefix.replace(/\/$/, '')}`
  // Git resolves links; the project's folders are as the person picked them.
  const picked = dir.endsWith(sub) ? dir.slice(0, dir.length - sub.length) : top
  // A bare repository has no main checkout: the one here stands for it.
  const main = common.endsWith('/.git') ? common.slice(0, -5) : top
  return { top: picked, main: main === top ? picked : main, sub }
}

/** `path` below `base`, with its slash; empty when it isn't below it. */
function below(base: string, path: string): string {
  return path.startsWith(`${base}/`) ? path.slice(base.length) : ''
}

/**
 * The project's folder in the main checkout, for a chat in `dir`: the
 * project's own folder there, or the whole checkout when the project has none
 * inside it (a folder that holds several repositories).
 */
function projectDir(
  dir: string,
  checkout: Checkout | null,
  project: Pick<ChatProject, 'folders'> | null,
): string {
  const own = (path: string) =>
    normalizeFolder(
      projectOf(
        path,
        (project?.folders ?? []).map((folder) => ({ folders: [folder] })),
      )?.folders[0] ?? '',
    )
  if (!checkout) return own(dir) || dir
  const { main, sub } = checkout
  const folder = own(main + sub)
  return below(main, folder) ? folder : main
}

/** A new worktree: the folder in it that stands for the project's. */
export async function worktreeScriptPlace(
  /** The folder the chat was started in. */
  dir: string,
  worktree: string,
  project: Pick<ChatProject, 'folders'> | null,
): Promise<ScriptPlace> {
  const from = normalizeFolder(dir)
  const checkout = await checkoutOf(from)
  const folder = projectDir(from, checkout, project)
  return {
    cwd: worktree + (checkout ? below(checkout.main, folder) : ''),
    env: { [PROJECT_DIR_ENV]: folder, [WORKTREE_DIR_ENV]: worktree },
  }
}

/** A chat's folder as it is, whether or not it is in a worktree. */
export async function chatScriptPlace(
  dir: string,
  project: Pick<ChatProject, 'folders'> | null,
): Promise<ScriptPlace> {
  const cwd = normalizeFolder(dir)
  const checkout = await checkoutOf(cwd)
  return {
    cwd,
    env: {
      [PROJECT_DIR_ENV]: projectDir(cwd, checkout, project),
      [WORKTREE_DIR_ENV]: checkout?.top ?? cwd,
    },
  }
}
