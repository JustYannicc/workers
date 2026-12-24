import { useRef, useState } from 'react'
import { Switch } from '@/components/shadcn/switch'
import { useChatSettings } from '@/hooks/use-chat-settings'
import { getDefaultBackend } from '@/lib/backend'
import type { GlobalWorktrees } from '@/lib/chat-worktree'
import { errText } from '@/lib/errors'
import { SettingsRow } from '../components/primitives'
import { GENERAL_ANCHOR } from '../lib/general-settings-index'

/**
 * Settings › Chat: whether new chats get a git worktree of their own, and
 * whether it starts from the remote. A project can say otherwise. Renders
 * only where the harness has the setting.
 */
export function WorktreeRows() {
  const settings = useChatSettings(getDefaultBackend().id === 'real')
  const [refused, setRefused] = useState<{
    key: keyof GlobalWorktrees
    message: string
  } | null>(null)
  const latest = useRef(0)
  const value = settings.worktrees
  if (!value) return null

  const save = (key: keyof GlobalWorktrees, on: boolean) => {
    const seq = ++latest.current
    setRefused(null)
    settings.setWorktrees({ [key]: on }).catch((err: unknown) => {
      if (seq === latest.current)
        setRefused({ key, message: `Not saved: ${errText(err)}` })
    })
  }
  const row = (key: keyof GlobalWorktrees, label: string, text: string) => ({
    label,
    description:
      refused?.key === key ? <span role="alert">{refused.message}</span> : text,
    control: (
      <Switch
        aria-label={label}
        checked={value[key]}
        onCheckedChange={(on) => save(key, on)}
      />
    ),
  })
  return (
    <>
      <SettingsRow
        id={GENERAL_ANCHOR.worktrees}
        {...row(
          'newChats',
          'New chats in their own worktree',
          'A chat in a git repository gets its own folder and branch.',
        )}
      />
      {value.newChats ? (
        <SettingsRow
          id={GENERAL_ANCHOR.worktreesFromRemote}
          {...row(
            'fromRemote',
            'Start worktrees from the remote',
            'Fetches the base branch first. Off starts from your local branch.',
          )}
        />
      ) : null}
    </>
  )
}
