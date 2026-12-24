/** The project's setup script in a new chat's worktree. */
import type { CreatedWorktree } from '@/lib/chat-worktree'
import {
  parseProjectScripts,
  setupScriptOf,
  worktreeScriptPlace,
} from '@/lib/project-scripts'
import { startScript } from '@/lib/script-runs'

/**
 * Start the setup script of the project the worktree was made for. Resolves
 * when the chat's first message may go out: at once, or with `wait` when the
 * script has ended, however it ended. Never rejects.
 */
export async function setUpWorktree(
  chatId: string,
  made: CreatedWorktree,
): Promise<void> {
  // A worktree that was there before is somebody's, and set up.
  if (!made.origin || made.created === false) return
  const { dir, project } = made.origin
  const script = setupScriptOf(parseProjectScripts(project?.scripts))
  if (!script || !project) return
  const holds = script.wait === true
  const run = startScript({
    chatId,
    projectId: project.id,
    script,
    holds,
    place: () => worktreeScriptPlace(dir, made.path, project),
  })
  if (holds) await run?.ended
}
