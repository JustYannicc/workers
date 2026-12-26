import { useRef, useState } from 'react'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/shadcn/select'
import { Switch } from '@/components/shadcn/switch'
import { useChatSettings } from '@/hooks/use-chat-settings'
import { getDefaultBackend } from '@/lib/backend'
import { useChatCapabilities } from '@/lib/chat-capabilities'
import type { GlobalWorktrees } from '@/lib/chat-worktree'
import { errText } from '@/lib/errors'
import { SettingsRow } from '../components/primitives'
import { GENERAL_ANCHOR } from '../lib/general-settings-index'
import { WorktreeListRow } from './WorktreeListRow'

const NEVER = 'never'
const DAYS = [7, 14, 30, 90]
const TIDY = 'Remove unused worktrees'

/**
 * Settings › Chat: whether new chats get a git worktree of their own, and
 * whether it starts from the remote. A project can say otherwise. And when a
 * worktree nobody uses any more goes. Renders only where the harness has the
 * setting.
 */
export function WorktreeRows() {
  const real = getDefaultBackend().id === 'real'
  const settings = useChatSettings(real)
  const { worktreeSweep, worktreeUsage } = useChatCapabilities(real)
  const [refused, setRefused] = useState<{
    key: keyof GlobalWorktrees
    message: string
  } | null>(null)
  const latest = useRef(0)
  const value = settings.worktrees
  if (!value) return null

  const save = (change: Partial<GlobalWorktrees>) => {
    const key = Object.keys(change)[0] as keyof GlobalWorktrees
    const seq = ++latest.current
    setRefused(null)
    settings.setWorktrees(change).catch((err: unknown) => {
      if (seq === latest.current)
        setRefused({ key, message: `Not saved: ${errText(err)}` })
    })
  }
  const description = (key: keyof GlobalWorktrees, text: string) =>
    refused?.key === key ? <span role="alert">{refused.message}</span> : text
  const row = (
    key: 'newChats' | 'fromRemote',
    label: string,
    text: string,
  ) => ({
    label,
    description: description(key, text),
    control: (
      <Switch
        aria-label={label}
        checked={value[key]}
        onCheckedChange={(on) => save({ [key]: on })}
      />
    ),
  })
  const { tidyAfterDays } = value
  // Another number, set over the API, is shown as it is.
  const days =
    tidyAfterDays && !DAYS.includes(tidyAfterDays)
      ? [...DAYS, tidyAfterDays].sort((a, b) => a - b)
      : DAYS
  const choices = [
    { value: NEVER, label: 'Never' },
    ...days.map((n) => ({
      value: String(n),
      label: `After ${n} ${n === 1 ? 'day' : 'days'}`,
    })),
  ]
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
      {worktreeSweep && tidyAfterDays !== undefined ? (
        <SettingsRow
          id={GENERAL_ANCHOR.worktreesTidy}
          label={TIDY}
          description={description(
            'tidyAfterDays',
            'Only ones made for a chat, that no open chat works in and that hold nothing unsaved or unpushed.',
          )}
          control={
            <Select<string>
              items={choices}
              value={tidyAfterDays ? String(tidyAfterDays) : NEVER}
              onValueChange={(next) => {
                if (next)
                  save({ tidyAfterDays: next === NEVER ? null : Number(next) })
              }}
            >
              <SelectTrigger aria-label={TIDY} className="min-w-40">
                <SelectValue />
              </SelectTrigger>
              <SelectContent align="end">
                {choices.map((choice) => (
                  <SelectItem key={choice.value} value={choice.value}>
                    {choice.label}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          }
        />
      ) : null}
      {worktreeUsage ? <WorktreeListRow /> : null}
    </>
  )
}
