import { useRef } from 'react'
import type { ScreenOption } from '@/components/workspace/use-screen-options'
import { useChatProjects } from '@/hooks/use-chat-projects'
import { useChatSettings } from '@/hooks/use-chat-settings'
import { upsertSavedFolder } from '@/lib/backend/folders'
import type { ChatProject } from '@/lib/backend/projects'
import { hideSideChats } from '@/lib/chat-aside'
import { useChatCapabilities } from '@/lib/chat-capabilities'
import { requestProjectChat } from '@/lib/chat-requests'
import { useConversationsCtx } from '@/lib/conversations-context'
import { unsentChat } from '@/lib/new-chat-draft'
import { projectOfChat } from '@/lib/project-clones'
import type { TabScreen } from '@/lib/workspace-tabs'
import type { AddProjectHost } from './use-add-project-views'

/** The console around the "Add project" screen: what it reads, where it leads. */
export function useAddProjectHost({
  live,
  chatId,
  screenOptions,
  openScreen,
  openChat,
  openWorker,
  onClose,
  onExit,
}: {
  /** A real engine, not the gallery. */
  live: boolean
  chatId: string | undefined
  screenOptions: readonly ScreenOption[]
  openScreen: (screen: TabScreen) => void
  openChat: (id: string) => void
  openWorker: (name: string) => void
  onClose: () => void
  onExit: () => void
}): {
  host: AddProjectHost
  openExistingProject: (project: ChatProject) => void
} {
  const { conversations, active, shellAvailable } = useConversationsCtx()
  const capabilities = useChatCapabilities(live)
  const { projects } = useChatProjects(live)
  const { settings } = useChatSettings(live)
  const now = useRef({ conversations, projects, activeId: active?.id })
  now.current = { conversations, projects, activeId: active?.id }

  const openFolderChat = (folder: string, forChat?: string) => {
    openScreen('chat')
    requestProjectChat({ folder, chatId: forChat })
  }
  const openLatestChat = (project: ChatProject, forChat?: string) => {
    const latest = forChat
      ? undefined
      : hideSideChats(now.current.conversations)
          .filter(
            (chat) =>
              !chat.draft &&
              !chat.parentId &&
              projectOfChat(chat, now.current.projects)?.id === project.id,
          )
          .sort((a, b) => b.updatedAt - a.updatedAt)[0]
    if (latest) openChat(latest.id)
    else openFolderChat(project.folders[0] ?? '', forChat)
  }

  const projectsFolder = settings?.projects_folder
  return {
    openExistingProject: (project) => openLatestChat(project),
    host: {
      projects,
      capabilities,
      canBrowse: shellAvailable,
      projectsFolder:
        typeof projectsFolder === 'string' && projectsFolder
          ? projectsFolder
          : null,
      currentProjectCwd: active
        ? (projectOfChat(active, projects)?.folders[0] ??
          active.workingDir ??
          null)
        : null,
      onClose,
      onExit,
      openProject: (_project, folder) => openFolderChat(folder, chatId),
      openExistingProject: (project) => openLatestChat(project, chatId),
      openFolder: async (folder) => {
        await upsertSavedFolder(folder)
        openFolderChat(folder, chatId)
      },
      openWorkerSetup: (worker) => {
        onClose()
        // Where accounts are connected, else the worker's own page, else its
        // row among the workers.
        const page =
          screenOptions.find(({ label }) => /^connections$/i.test(label)) ??
          screenOptions.find(({ source }) => source === worker)
        if (page && worker !== 'ide') openScreen(page.value)
        else openWorker(worker)
      },
      captureProjectOpen: () => {
        const { activeId } = now.current
        return () =>
          now.current.activeId === activeId &&
          (chatId === undefined ||
            unsentChat(now.current.conversations, chatId) !== undefined)
      },
    },
  }
}
