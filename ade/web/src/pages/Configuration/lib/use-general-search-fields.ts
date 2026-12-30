import { useMemo } from 'react'
import { useChatSettings } from '@/hooks/use-chat-settings'
import { useSkipPermissions } from '@/hooks/use-skip-permissions'
import { getDefaultBackend } from '@/lib/backend'
import { useChatCapabilities } from '@/lib/chat-capabilities'
import { offeredWorktrees } from '@/lib/chat-worktree'
import { parseNextPromptSetting } from '@/lib/next-prompt'
import { generalSearchFields } from './general-settings-index'
import type { SettingsSearchField } from './settings-search'

/** The rows of the General page that this engine shows, for a search. */
export function useGeneralSearchFields(
  approvalGateAvailable: boolean,
): SettingsSearchField[] {
  const live = getDefaultBackend().id === 'real'
  // Chat › Projects and Session descriptions render on engines that have them.
  const caps = useChatCapabilities(live)
  const skipPermissions = useSkipPermissions(live).visible
  const chatSettings = useChatSettings(live)
  const nextPrompt = parseNextPromptSetting(chatSettings.settings) !== null
  const projectsFolder = chatSettings.projectsFolder !== undefined
  const carryOn = chatSettings.carryOn !== null
  const worktrees =
    offeredWorktrees(chatSettings.worktrees, caps.createWorktrees) !== null
  const { projects, harnesses, harnessRetry: claudeAccounts } = caps
  const descriptions = caps.chatSettings && caps.setDescription
  const autocompact = caps.autocompact && caps.chatSettings
  return useMemo(
    () =>
      generalSearchFields(approvalGateAvailable, {
        projects,
        descriptions,
        claudeAccounts,
        skipPermissions,
        nextPrompt,
        carryOn,
        worktrees,
        projectsFolder,
        autocompact,
        harnesses,
      }),
    [
      approvalGateAvailable,
      projects,
      descriptions,
      claudeAccounts,
      skipPermissions,
      nextPrompt,
      carryOn,
      worktrees,
      projectsFolder,
      autocompact,
      harnesses,
    ],
  )
}
