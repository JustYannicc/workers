/**
 * The project's setup script in a new chat's worktree, and the chat's first
 * message while it waits for one.
 */
import type { CreatedWorktree } from '@/lib/chat-worktree'
import {
  parseProjectScripts,
  setupScriptOf,
  worktreeScriptPlace,
} from '@/lib/project-scripts'
import { startScript } from '@/lib/script-runs'

const HELD_KEY = 'iii-held-message:'
/** Messages this page still sends itself. */
const waiting = new Set<string>()

/**
 * Start the setup script of the project the worktree was made for. Resolves
 * when the chat's first message may go out: at once, or with `wait` when the
 * script has ended, however it ended. Never rejects.
 */
export async function setUpWorktree(
  chatId: string,
  made: CreatedWorktree,
  message: string,
): Promise<void> {
  // A worktree that was there before is somebody's, and set up.
  if (!made.origin || made.created === false) return
  const { dir, project } = made.origin
  const script = setupScriptOf(parseProjectScripts(project?.scripts))
  if (!script) return
  const holds = script.wait === true
  const run = startScript({
    chatId,
    script,
    holds,
    place: () => worktreeScriptPlace(dir, made.path, project),
  })
  if (!holds || !run) return
  waiting.add(chatId)
  store(chatId, message)
  await run.ended
  waiting.delete(chatId)
  store(chatId, null)
}

function store(chatId: string, message: string | null): void {
  try {
    // This tab's own: another one must not offer a message this one sends.
    if (message) sessionStorage.setItem(HELD_KEY + chatId, message)
    else sessionStorage.removeItem(HELD_KEY + chatId)
  } catch {
    // Without it only a reload in the middle of the wait loses the text.
  }
}

/** The message a reload kept from going out, once; null when there is none. */
export function takeHeldMessage(chatId: string): string | null {
  if (waiting.has(chatId)) return null
  try {
    const message = sessionStorage.getItem(HELD_KEY + chatId)
    store(chatId, null)
    return message
  } catch {
    return null
  }
}
