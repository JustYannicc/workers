import { X } from '@iii-workers/icons'
import type { ReactNode } from 'react'
import { useEffect, useState } from 'react'
import { FolderGlyph } from '@/components/projects/ProjectDot'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogTitle,
} from '@/components/ui/Dialog'
import { IconButton } from '@/components/ui/IconButton'
import { hashForWorkersConfiguration } from '@/hooks/use-hash-route'
import type { GrantedDirs } from '@/lib/backend/filesystem-grants'
import { getShellHostRoots } from '@/lib/backend/shell-roots'

const SHELL_HOST_ROOTS_HASH = hashForWorkersConfiguration('ide', [
  'fs',
  'host_roots',
])

interface FilesystemAccessDialogProps {
  open: boolean
  onOpenChange: (open: boolean) => void
  /** The conversation's session workspace — always allowed, no revoke. */
  workingDir?: string | null
  /** Granted dirs (plain path strings), for this session and for all. */
  grants: GrantedDirs
  /** False when the harness's filesystem-grants functions aren't registered. */
  grantsSupported: boolean
  onRevoke: (root: string, from: keyof GrantedDirs) => void | Promise<void>
  /** Called on open so the grants list is fresh. */
  onRefreshGrants: () => void | Promise<void>
  /** Shows a hint that revoking mid-turn may make the agent ask again. */
  sessionBusy?: boolean
  /** Whether the working directory is an enforced boundary with approval recovery. */
  workspaceScoped: boolean
}

/**
 * Folder-access management surface (§5): the session's workspace (always
 * allowed, no revoke), this session's grants and those of every session (both
 * revocable), and the folders the IDE is limited to (`fs.host_roots`,
 * read-only, deep-links to the existing editor), which are not the agents'
 * but the file pages'. Opened from the prompt-card footer link and the
 * ChatView working-dir footer row.
 */
export function FilesystemAccessDialog({
  open,
  onOpenChange,
  workingDir,
  grants,
  grantsSupported,
  onRevoke,
  onRefreshGrants,
  sessionBusy,
  workspaceScoped,
}: FilesystemAccessDialogProps) {
  // `undefined` while it loads, `null` when it could not be read.
  const [shellRoots, setShellRoots] = useState<string[] | null>()

  useEffect(() => {
    if (!open) return
    void onRefreshGrants()
    void getShellHostRoots().then(setShellRoots)
  }, [open, onRefreshGrants])

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-w-lg">
        <DialogTitle className="text-sm">Filesystem access</DialogTitle>
        <DialogDescription className="mt-1">
          {workspaceScoped
            ? 'folders the agent can read and write in this conversation.'
            : 'the working directory sets where commands start; IDE configuration controls access.'}
        </DialogDescription>

        {!workspaceScoped ? (
          <p className="mt-3 font-mono text-meta leading-5 text-ink-faint">
            filesystem approvals are off, so nothing is asked. folders allowed
            earlier and the IDE's own list below still count.
          </p>
        ) : null}

        <div className="mt-5 flex flex-col gap-5">
          <FolderGroup title="workspace">
            {workingDir ? (
              <div className="flex items-start gap-2 px-2 py-1.5">
                <FolderGlyph className="mt-0.5" />
                <div className="min-w-0 flex-1">
                  <span
                    dir="rtl"
                    className="block truncate text-left font-mono text-xs text-ink"
                    title={workingDir}
                  >
                    {workingDir}
                  </span>
                  <span className="block font-mono text-meta text-ink-ghost">
                    {workspaceScoped
                      ? 'Workspace boundary; change it with the directory picker'
                      : 'Command starting folder, not an access boundary'}
                  </span>
                </div>
              </div>
            ) : (
              <div className="px-2 py-1.5 font-mono text-meta text-ink-ghost">
                No working directory set.
              </div>
            )}
          </FolderGroup>

          {grantsSupported ? (
            <FolderGroup title="allowed this session">
              {sessionBusy ? (
                <p className="px-2 pb-1.5 font-mono text-meta text-ink-faint">
                  the agent is running — revoking a folder it's using will make
                  it ask again.
                </p>
              ) : null}
              <GrantedFolders
                dirs={grants.session}
                empty="Nothing granted beyond the workspace."
                tooltip="Revoke this session's access"
                onRevoke={(dir) => void onRevoke(dir, 'session')}
              />
            </FolderGroup>
          ) : null}

          {grantsSupported ? (
            <FolderGroup title="always allowed (all sessions)">
              <GrantedFolders
                dirs={grants.everySession}
                empty="No folder is always allowed."
                tooltip="Revoke it for every session"
                onRevoke={(dir) => void onRevoke(dir, 'everySession')}
              />
            </FolderGroup>
          ) : null}

          <FolderGroup title="folders the IDE opens">
            {shellRoots?.length ? (
              <p className="px-2 pt-1.5 font-mono text-meta text-ink-faint">
                {workspaceScoped ? 'the file pages open' : 'the IDE opens'} only
                these. An earlier “always allow” may have put a folder here. An
                empty list opens every folder, unless the IDE is set to need
                one.
              </p>
            ) : null}
            {shellRoots === undefined ? (
              <div className="px-2 py-1.5 font-mono text-meta text-ink-ghost">
                Loading…
              </div>
            ) : shellRoots === null ? (
              <div className="px-2 py-1.5 font-mono text-meta text-ink-ghost">
                The IDE's settings could not be read.
              </div>
            ) : shellRoots.length === 0 ? (
              <div className="px-2 py-1.5 font-mono text-meta text-ink-ghost">
                No limit set.
              </div>
            ) : (
              <div className="flex flex-col">
                {shellRoots.map((dir) => (
                  <div
                    key={dir}
                    className="flex items-center gap-2 px-2 py-1.5"
                  >
                    <FolderGlyph />
                    <span
                      dir="rtl"
                      className="min-w-0 flex-1 truncate text-left font-mono text-xs text-ink"
                      title={dir}
                    >
                      {dir}
                    </span>
                  </div>
                ))}
              </div>
            )}
            <a
              href={SHELL_HOST_ROOTS_HASH}
              onClick={() => onOpenChange(false)}
              className="mt-1 inline-block px-2 font-mono text-meta text-accent-ink hover:underline"
            >
              Edit in IDE configuration →
            </a>
          </FolderGroup>
        </div>
      </DialogContent>
    </Dialog>
  )
}

function GrantedFolders({
  dirs,
  empty,
  tooltip,
  onRevoke,
}: {
  dirs: string[]
  empty: string
  tooltip: string
  onRevoke: (dir: string) => void
}) {
  if (dirs.length === 0) {
    return (
      <div className="px-2 py-1.5 font-mono text-meta text-ink-ghost">
        {empty}
      </div>
    )
  }
  return (
    <div className="flex flex-col">
      {dirs.map((dir) => (
        <div
          key={dir}
          className="group flex items-center gap-2 px-2 py-1.5 hover:bg-surface-hover"
        >
          <FolderGlyph />
          <span
            dir="rtl"
            className="min-w-0 flex-1 truncate text-left font-mono text-xs text-ink"
            title={dir}
          >
            {dir}
          </span>
          <span className="flex shrink-0 opacity-0 transition-opacity group-hover:opacity-100 has-focus-visible:opacity-100">
            <IconButton
              label={`revoke access to ${dir}`}
              tooltip={tooltip}
              size="xs"
              onClick={() => onRevoke(dir)}
            >
              <X className="size-4" aria-hidden />
            </IconButton>
          </span>
        </div>
      ))}
    </div>
  )
}

function FolderGroup({
  title,
  children,
}: {
  title: string
  children: ReactNode
}) {
  return (
    <section>
      <h3 className="mb-1 iii-ui-eyebrow">{title}</h3>
      <div className="border border-border">{children}</div>
    </section>
  )
}
