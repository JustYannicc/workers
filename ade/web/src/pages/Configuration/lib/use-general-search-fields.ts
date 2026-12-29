import { useMemo } from 'react'
import { useChatProjects } from '@/hooks/use-chat-projects'
import { useChatSettings } from '@/hooks/use-chat-settings'
import { useSkipPermissions } from '@/hooks/use-skip-permissions'
import { getDefaultBackend } from '@/lib/backend'
import { useChatCapabilities } from '@/lib/chat-capabilities'
import { repositorySettings } from '@/lib/repository-settings'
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
  const settings = useChatSettings(live)
  const worktrees = settings.worktrees !== null
  const carryOn = settings.carryOn !== null
  const newChats = settings.newChats !== null
  const repositories = repositorySettings(settings.settings) !== null
  const phoneNotices = settings.phoneNotices !== null
  const nextPrompt = parseNextPromptSetting(settings.settings) !== null
  const registryAgents = caps.harnesses && caps.agentRegistry
  const switchable = useChatProjects(live).toolSwitches.length > 0
  const { projects, harnesses, harnessRetry: claudeAccounts } = caps
  const { notices, notifications } = caps
  const descriptions = caps.chatSettings && caps.setDescription
  const autocompact = caps.autocompact && caps.chatSettings
  const tools = switchable && caps.chatSettings
  return useMemo(
    () =>
      generalSearchFields(approvalGateAvailable, {
        projects,
        descriptions,
        claudeAccounts,
        skipPermissions,
        worktrees,
        carryOn,
        newChats,
        registryAgents,
        autocompact,
        tools,
        harnesses,
        repositories,
        notices,
        notifications,
        phoneNotices,
        nextPrompt,
      }),
    [
      approvalGateAvailable,
      projects,
      descriptions,
      claudeAccounts,
      skipPermissions,
      worktrees,
      carryOn,
      newChats,
      registryAgents,
      autocompact,
      tools,
      harnesses,
      repositories,
      notices,
      notifications,
      phoneNotices,
      nextPrompt,
    ],
  )
}
