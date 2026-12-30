/** A project from a repository's address, asked for once and answered once. */
import { applyProject, refreshChatProjects } from '@/hooks/use-chat-projects'
import {
  attemptKey,
  cloneProject,
  projectErrorMessage,
  settleAttempt,
} from '@/lib/backend/project-clones'
import { type ChatProject, parseProjectError } from '@/lib/backend/projects'
import { holdProjectCloneToasts } from '@/lib/project-clones'

export interface CloneAttempt {
  readonly url: string
  /** Another project may have it, and its folder's name may be taken. */
  readonly second_copy?: true
}

export type CloneOutcome =
  | { readonly kind: 'cloning'; readonly project: ChatProject }
  /** Another project here has this repository. */
  | {
      readonly kind: 'repository-exists'
      readonly projectId: string
      readonly projectName: string
    }
  | { readonly kind: 'refused'; readonly message: string }

async function cloneOnce(attempt: CloneAttempt): Promise<ChatProject> {
  try {
    const project = await cloneProject({ ...attempt, key: attemptKey(attempt) })
    settleAttempt(attempt)
    return project
  } catch (error) {
    settleAttempt(attempt, error)
    throw error
  }
}

/**
 * Nobody chooses the folder, so one of that name with something else in it is
 * no reason to stop: as a second copy, the clone gets the next free name.
 */
async function cloneSomewhereFree(attempt: CloneAttempt): Promise<ChatProject> {
  try {
    return await cloneOnce(attempt)
  } catch (error) {
    const code = parseProjectError(error)?.code
    if (code !== 'folder_taken' && code !== 'folder_not_free') throw error
    if (attempt.second_copy) throw error
    return await cloneOnce({ ...attempt, second_copy: true })
  }
}

export async function startProjectClone(
  attempt: CloneAttempt,
): Promise<CloneOutcome> {
  // The harness tells of the project before this call has its answer.
  const release = holdProjectCloneToasts()
  try {
    const project = await cloneSomewhereFree(attempt)
    applyProject(project)
    void refreshChatProjects()
    return { kind: 'cloning', project }
  } catch (error) {
    const refused = parseProjectError(error)
    if (refused?.code === 'repository_exists' && refused.project_id)
      return {
        kind: 'repository-exists',
        projectId: refused.project_id,
        projectName: refused.project_name ?? '',
      }
    return { kind: 'refused', message: projectErrorMessage(error) }
  } finally {
    release()
  }
}
