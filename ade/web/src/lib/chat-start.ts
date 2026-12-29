/**
 * The start of a new chat: from its first send until its session exists. If
 * the chat gets a git worktree, that takes as long as a fetch and a checkout.
 *
 * The state is the chat's, not the open view's: while a chat starts, no view
 * sends it again, "New chat" does not hand it out, and Stop can end the wait
 * from wherever it is opened.
 */

import {
  CHAT_SETTINGS_GET_FUNCTION_ID,
  getChatSettings,
  listProjects,
  PROJECTS_CREATE_FUNCTION_ID,
  projectOf,
} from '@/lib/backend/projects'
import { getChatCapabilities } from '@/lib/chat-capabilities'
import {
  type CreatedWorktree,
  parseGlobalWorktrees,
  WORKTREE_CREATE_FUNCTION_ID,
  type WorktreeStart,
  worktreeNotice,
  worktreeStart,
} from '@/lib/chat-worktree'
import { errText } from '@/lib/errors'
import { getIiiClient } from '@/lib/iii-client'
import { mintId } from '@/lib/session-id'
import { fetchNewChatWorkingDir } from '@/lib/working-dir'
import type { Conversation, UserMessage } from '@/types/chat'

/** Outwaits the worker's own limits: 30 s for a fetch, 600 s for the files,
    and twice as much again to take back what was half made. */
const CREATE_TIMEOUT_MS = 1_900_000
/** The IDE worker's code for a folder it can make no worktree of. */
const NO_WORKTREE = 'S223'
/** Its code for one that was stopped, with nothing of it left. */
const TAKEN_BACK = 'S225'
const SETUP_CANCEL_FUNCTION_ID = 'shell::worktree::setup::cancel'

/* ── which chats are starting ───────────────────────────────────────── */

const starting = new Map<string, { message: UserMessage; stop: () => void }>()
const listeners = new Set<() => void>()
const changed = () => {
  for (const listener of listeners) listener()
}

export function onChatStarts(listener: () => void): () => void {
  listeners.add(listener)
  return () => listeners.delete(listener)
}

export function isChatStarting(chatId: string): boolean {
  return starting.has(chatId)
}

/** End the wait of a chat that starts, and have a worktree that is still being
    made for it taken back. False when none starts. */
export function stopChatStart(chatId: string): boolean {
  const start = starting.get(chatId)
  start?.stop()
  takeBack(chatId)
  return start !== undefined
}

/** The first message of a chat that starts, as the row it will be there. */
export function startingMessage(chatId: string): UserMessage | undefined {
  return starting.get(chatId)?.message
}

/**
 * Mark the chat as starting with `message`. `stopped` resolves when somebody
 * stops it; `end` takes the mark away, before the message is given back: what
 * the browser keeps of the chat has the message in it until then. Null when
 * the chat starts already.
 */
export function beginChatStart(
  chatId: string,
  message: UserMessage,
): { stopped: Promise<'stopped'>; end: () => void } | null {
  if (starting.has(chatId)) return null
  let stop = () => {}
  const stopped = new Promise<'stopped'>((resolve) => {
    stop = () => resolve('stopped')
  })
  starting.set(chatId, { message, stop })
  changed()
  return {
    stopped,
    end: () => {
      if (starting.get(chatId)?.message !== message) return
      starting.delete(chatId)
      changed()
    },
  }
}

/** Chats whose worktree the IDE worker makes right now. */
const making = new Set<string>()

export function isMakingWorktree(chatId: string): boolean {
  return making.has(chatId)
}

/* ── where a new chat works ─────────────────────────────────────────── */

export interface ChatStart {
  /** Where it works; null for a chat without a folder. */
  folder: string | null
  /** Its own worktree; null when it works in the folder it was given. */
  worktree: CreatedWorktree | null
  /** The project it belongs to: a worktree lies outside the project's folder. */
  projectId?: string
  /** What the person should read before the agent begins. */
  notice?: string
}

type NewChat = Pick<
  Conversation,
  | 'id'
  | 'draft'
  | 'parentId'
  | 'projectId'
  | 'workingDir'
  | 'keepFolder'
  | 'noProject'
  | 'ownWorktree'
>

/** A worktree that is made for a chat, or was and is not taken yet. */
interface Making {
  from: string
  start: Promise<ChatStart>
  /** The worker's handle on the call, new for each and only until it answers:
      a worktree it has handed out is never taken back. */
  setup?: string
  /** Somebody stopped it: only its own answer says what became of it. */
  stopped?: boolean
}
const unused = new Map<string, Making>()

/**
 * Only for a call that has not answered. Nobody waits for this, and nothing is
 * read from its answer: the call's own one tells (`startNewChat`). No branch is
 * ever named to `create` here, so its folder is one that nobody else asks for.
 */
function takeBack(chatId: string): void {
  const one = unused.get(chatId)
  if (!one) return
  one.stopped = true
  const id = one.setup
  one.setup = undefined
  if (!id) return
  void getIiiClient()
    .then((client) => client.call(SETUP_CANCEL_FUNCTION_ID, { id }))
    .catch(() => undefined)
}

/** After a Stop: why something of the worktree may still be there. Null when
    nothing is, or when it was made after all and the next send takes it. */
export async function whatStopLeft(chatId: string): Promise<string | null> {
  try {
    await unused.get(chatId)?.start
    return null
  } catch (err) {
    return err instanceof Stopped || codeOf(err) === TAKEN_BACK
      ? null
      : errText(err)
  }
}

/** Stopped before the worker was asked: there is nothing to take back. */
class Stopped extends Error {}

const codeOf = (err: unknown) => (err as { code?: unknown } | null)?.code
/** The worker's own error, and not one of the way to it. */
const isWorkers = (err: unknown) => /^S\d+$/.test(String(codeOf(err)))

/** The chat's session exists, so its worktree is taken. */
export function chatStarted(chatId: string): void {
  unused.delete(chatId)
}

/**
 * Where a new chat works, with its worktree made now if it gets one; null
 * for a chat that has started or keeps its folder. Called before the chat's
 * session exists, so that a failure leaves an unsent draft and the next try
 * makes a worktree again. A worktree already made for the chat is used, also
 * one that was done before a Stop reached it; one that was not is made anew.
 */
export async function startNewChat(chat: NewChat): Promise<ChatStart | null> {
  if (!chat.draft || chat.parentId || chat.keepFolder || chat.noProject)
    return null
  const begun = starting.get(chat.id)
  // Nobody waits for this start any more, and another one may have begun.
  const over = () => starting.get(chat.id) !== begun
  const how = await wanted(chat)
  if (!('from' in how)) return how
  const from = JSON.stringify([how.dir, how.projectId, how.from])
  const known = unused.get(chat.id)
  if (known?.from === from) {
    if (!known.stopped) return known.start
    // It was cut off, or done in that very moment. Never a second one before
    // the first has said which.
    const made = await known.start.catch((err: unknown) => {
      if (err instanceof Stopped || isWorkers(err)) return null
      // No answer at all, as when the connection broke: nobody knows what is
      // there. The person hears that first, and decides on another one.
      throw err
    })
    if (made) return made
  }
  if (over()) throw new Stopped()
  const one = { from } as Making
  one.start = make(how, chat.id, one, over)
  unused.set(chat.id, one)
  one.start.catch(() => {
    if (unused.get(chat.id) === one) unused.delete(chat.id)
  })
  return one.start
}

interface Wanted {
  dir: string
  projectId?: string
  from: WorktreeStart
  /** The person asked for it in this very chat. */
  picked: boolean
}

/** Read afresh for every start: what was read when the page opened knows
    nothing of a harness that came up later. */
async function wanted(chat: NewChat): Promise<Wanted | ChatStart> {
  const harness = await functions('harness::')
  if (harness.size === 0) throw new Error('the harness is not there. Try again')
  const dir = chat.workingDir ?? (await fetchNewChatWorkingDir())
  const plain: ChatStart = { folder: dir, worktree: null }
  if (!harness.has(CHAT_SETTINGS_GET_FUNCTION_ID)) {
    // It was there when the page last looked: a harness that is coming up.
    if (getChatCapabilities().chatSettings)
      throw new Error('the harness is still starting. Try again')
    return plain
  }
  const settings = parseGlobalWorktrees(await getChatSettings())
  if (!settings) return plain
  const list = harness.has(PROJECTS_CREATE_FUNCTION_ID)
    ? await listProjects()
    : { projects: [] }
  const project = chat.projectId
    ? list.projects.find((p) => p.id === chat.projectId)
    : projectOf(dir, list.projects)
  const from = worktreeStart(settings, project, chat.ownWorktree)
  if (!from) return plain
  // Without this it would run wherever the harness was started.
  if (!dir) throw new Error('no folder is known yet. Pick one and send again')
  const projectId = chat.projectId ?? project?.id
  return {
    dir,
    from,
    picked: chat.ownWorktree === true,
    ...(projectId ? { projectId } : {}),
  }
}

/** The registered functions under `prefix`; none when the worker is not there. */
async function functions(prefix: string): Promise<Set<unknown>> {
  const client = await getIiiClient()
  const answer = await client.call<{ functions?: { function_id?: unknown }[] }>(
    'engine::functions::list',
    { prefix, include_internal: true },
  )
  return new Set((answer?.functions ?? []).map((f) => f.function_id))
}

/** Make the worktree. Only "none can be made here" is an answer; any other
    failure throws, so that nothing runs in the person's own checkout. */
async function make(
  { dir, projectId, from, picked }: Wanted,
  chatId: string,
  one: Making,
  over: () => boolean,
): Promise<ChatStart> {
  const inFolder = (why?: string): ChatStart => ({
    folder: dir,
    worktree: null,
    ...(why
      ? {
          notice: `this chat works in the folder itself, without a worktree: ${why}.`,
        }
      : {}),
  })
  const ide = await functions('shell::')
  if (ide.size === 0) throw new Error('the IDE worker is not there. Try again')
  if (!ide.has(WORKTREE_CREATE_FUNCTION_ID))
    return inFolder('the IDE worker is too old to make one')
  const client = await getIiiClient()
  if (over() || one.stopped) throw new Stopped()
  if (ide.has(SETUP_CANCEL_FUNCTION_ID)) one.setup = mintId('worktree-')
  making.add(chatId)
  changed()
  try {
    const made = await client.call<CreatedWorktree>(
      WORKTREE_CREATE_FUNCTION_ID,
      {
        path: dir,
        from_remote: from.fromRemote,
        ...(one.setup ? { setup: one.setup } : {}),
      },
      { timeoutMs: CREATE_TIMEOUT_MS },
    )
    return {
      folder: made.folder,
      worktree: made,
      ...(projectId ? { projectId } : {}),
      notice: worktreeNotice(made),
    }
  } catch (err) {
    if (codeOf(err) !== NO_WORKTREE) throw err
    const why = errText(err).replace(/^S\d+: /, '')
    // A plain folder never had a worktree to miss, unless somebody picked one.
    const plainFolder = why.includes('not in a git repository')
    return inFolder(plainFolder && !picked ? undefined : why)
  } finally {
    one.setup = undefined
    making.delete(chatId)
    changed()
  }
}
