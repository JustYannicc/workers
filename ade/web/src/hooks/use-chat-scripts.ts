import { useSyncExternalStore } from 'react'
import { useChatProjects } from '@/hooks/use-chat-projects'
import { useChatSettings } from '@/hooks/use-chat-settings'
import { useScriptRuns } from '@/hooks/use-script-runs'
import type { ChatProject } from '@/lib/backend/projects'
import {
  lastScriptOf,
  rememberLastScript,
  subscribeLastScript,
} from '@/lib/last-script'
import {
  chatScriptPlace,
  type ProjectScript,
  parseProjectScripts,
  projectOfChat,
} from '@/lib/project-scripts'
import { type ScriptRun, startScript } from '@/lib/script-runs'
import type { Conversation } from '@/types/chat'

export interface ChatScripts {
  project: ChatProject
  scripts: readonly ProjectScript[]
  /** The one a single click runs: the one run last, else the first that
      doesn't run by itself. */
  main?: ProjectScript
  /** What runs or ran for this chat, oldest first. */
  runs: readonly ScriptRun[]
  /** Start it in the chat's folder; asks first, and never starts it twice. */
  run: (script: ProjectScript) => void
}

/**
 * The scripts of a chat's project; null without a folder or a project, and
 * where there are none and none can be added.
 */
export function useChatScripts(
  conversation: Pick<Conversation, 'id' | 'projectId' | 'workingDir'>,
  /** Off, nothing is read for it. */
  enabled = true,
): ChatScripts | null {
  const dir = conversation.workingDir
  const { projects } = useChatProjects(enabled && Boolean(dir))
  // A harness without this setting keeps no scripts: its project dialog has none.
  const { worktrees } = useChatSettings(enabled && Boolean(dir))
  const runs = useScriptRuns(conversation.id)
  const project = projectOfChat(conversation, projects)
  const readLast = () => (project ? lastScriptOf(project.id) : undefined)
  const last = useSyncExternalStore(subscribeLastScript, readLast, readLast)
  if (!enabled || !dir || !project) return null
  const scripts = parseProjectScripts(project.scripts)
  if (scripts.length === 0 && !worktrees) return null
  return {
    project,
    scripts,
    main:
      scripts.find(({ id }) => id === last) ??
      scripts.find((script) => !script.on_worktree_create) ??
      scripts[0],
    runs,
    run: (script) => {
      rememberLastScript(project.id, script.id)
      startScript({
        chatId: conversation.id,
        projectId: project.id,
        script,
        place: () => chatScriptPlace(dir, project),
      })
    },
  }
}
