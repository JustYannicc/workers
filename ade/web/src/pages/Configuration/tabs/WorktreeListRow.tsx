import { formatDateTime } from '@iii-dev/console-ui/format'
import { useRef, useState } from 'react'
import { Button } from '@/components/shadcn/button'
import { useConfirm } from '@/components/ui/ConfirmDialog'
import { listProjects } from '@/lib/backend/projects'
import { errText } from '@/lib/errors'
import {
  type ChatWorktree,
  listChatWorktrees,
  removeChatWorktree,
  usageText,
  worktreeUsage,
} from '@/lib/worktree-list'
import { SettingsRow } from '../components/primitives'
import { GENERAL_ANCHOR } from '../lib/general-settings-index'

interface Shown extends ChatWorktree {
  /** What it takes, once the worker has looked. */
  size?: string
  /** It is being removed. */
  going?: boolean
  /** Why it is still there. */
  note?: string
}

/**
 * Settings › Chat: the worktrees made for chats in the projects' folders, what
 * each one takes on the disk, and taking one away. Read when asked for: the
 * worker looks at every file.
 */
export function WorktreeListRow() {
  const [rows, setRows] = useState<Shown[] | null>(null)
  const [reading, setReading] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const { confirm, dialog } = useConfirm()
  // A newer look, or none any more, ends the one before.
  const look = useRef(0)

  const patch = (path: string, change: Partial<Shown>) =>
    setRows(
      (list) =>
        list?.map((row) => (row.path === path ? { ...row, ...change } : row)) ??
        null,
    )

  const show = async () => {
    const mine = ++look.current
    setReading(true)
    setError(null)
    try {
      // Read now: without the projects, "There are none" would be a guess.
      const { projects } = await listProjects()
      const folders = new Set(projects.flatMap((p) => p.folders))
      const { worktrees: list, missed } = await listChatWorktrees([...folders])
      if (mine !== look.current) return
      setRows(list)
      setError(missed)
      // One after the other: each reads a whole checkout.
      for (const { path, folder_gone } of list) {
        if (mine !== look.current) return
        if (folder_gone) continue
        const size = await worktreeUsage(path).then(usageText, () => undefined)
        if (mine === look.current) patch(path, { size })
      }
    } catch (err) {
      if (mine === look.current) setError(errText(err))
    } finally {
      if (mine === look.current) setReading(false)
    }
  }
  const hide = () => {
    look.current += 1
    setReading(false)
    setRows(null)
  }

  const remove = async (row: Shown) => {
    const yes = await confirm({
      title: `Remove ${nameOf(row.path)}?`,
      description:
        'Its folder and the branch made for it go. It stays when something in it is nowhere else. A chat that works there has to pick another folder.',
      confirmLabel: 'Remove',
      tone: 'danger',
    })
    if (!yes) return
    patch(row.path, { going: true, note: undefined })
    const note = await removeChatWorktree(row.path)
    if (note) patch(row.path, { going: false, note })
    else setRows((list) => list?.filter((r) => r.path !== row.path) ?? null)
  }

  return (
    <>
      <SettingsRow
        id={GENERAL_ANCHOR.worktreesList}
        label="Worktrees made for chats"
        description={
          error ? (
            <span role="alert">
              {rows ? 'Not every folder could be read' : 'Could not be read'}:{' '}
              {error}
            </span>
          ) : (
            'In the folders of your projects, with what each one takes on the disk.'
          )
        }
        control={
          <Button
            variant="outline"
            disabled={reading && rows === null}
            aria-expanded={rows !== null}
            onClick={rows ? hide : () => void show()}
          >
            {rows ? 'Hide' : 'Show'}
          </Button>
        }
      />
      {rows ? (
        <li data-worktree-list="" className="px-4 py-3">
          {rows.length === 0 ? (
            <p className="text-sm text-muted-foreground">
              {error
                ? 'None in the folders that could be read.'
                : 'There are none.'}
            </p>
          ) : (
            <ul className="flex flex-col divide-y divide-border">
              {rows.map((row) => (
                <li
                  key={row.path}
                  data-worktree={row.path}
                  className="flex min-w-0 items-start gap-3 py-2 first:pt-0 last:pb-0"
                >
                  <div className="min-w-0 flex-1">
                    <p
                      className="truncate text-sm text-foreground"
                      title={row.path}
                    >
                      {nameOf(row.path)}
                    </p>
                    <p className="text-xs text-muted-foreground">
                      {factsOf(row, reading)}
                    </p>
                    {row.note ? (
                      <p role="alert" className="text-xs text-alert">
                        {row.note}
                      </p>
                    ) : null}
                  </div>
                  <Button
                    size="sm"
                    variant="ghost"
                    disabled={row.going}
                    aria-label={`Remove ${nameOf(row.path)}`}
                    onClick={() => void remove(row)}
                  >
                    {row.going ? 'Removing' : 'Remove'}
                  </Button>
                </li>
              ))}
            </ul>
          )}
        </li>
      ) : null}
      {dialog}
    </>
  )
}

const nameOf = (path: string) => path.slice(path.lastIndexOf('/') + 1)

function factsOf(row: Shown, reading: boolean): string {
  return [
    row.branch,
    row.last_used_at ? `last used ${formatDateTime(row.last_used_at)}` : null,
    row.folder_gone
      ? 'its folder is gone'
      : (row.size ?? (reading ? 'looking at its files' : null)),
  ]
    .filter(Boolean)
    .join(' · ')
}
