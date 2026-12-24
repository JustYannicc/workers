import { useId } from 'react'
import type {
  GlobalWorktrees,
  ProjectWorktree,
  WorktreeMode,
} from '@/lib/chat-worktree'
import { ProjectSegments } from './ProjectSegments'

const MODES: readonly WorktreeMode[] = ['inherit', 'on', 'off']

function label(mode: WorktreeMode, global: GlobalWorktrees): string {
  if (mode === 'inherit')
    return global.newChats ? 'Default (Worktree)' : 'Default (Folder)'
  return mode === 'on' ? 'Worktree' : 'Folder'
}

/**
 * The project dialog's "New chats": in a git worktree of their own, in the
 * project's folder, or as the global setting says; and the branch a worktree
 * starts from. The dialog keeps the draft and sends it with
 * `harness::projects::create|update` (`worktree`).
 */
export function ProjectWorktreeSection({
  value,
  onChange,
  global,
  error,
}: {
  value: ProjectWorktree
  onChange: (next: ProjectWorktree) => void
  global: GlobalWorktrees
  error?: string
}) {
  const ids = useId()
  const uses =
    value.mode === 'on' || (value.mode === 'inherit' && global.newChats)
  return (
    <fieldset
      data-project-worktree=""
      aria-describedby={error ? `${ids}-error` : undefined}
      className="flex min-w-0 flex-col gap-2"
    >
      <legend className="mb-2 text-sm font-medium text-ink">
        New chats start in
      </legend>
      <ProjectSegments
        wrap
        name={`${ids}-mode`}
        idPrefix={ids}
        segments={MODES.map((mode) => ({
          value: mode,
          label: label(mode, global),
        }))}
        value={value.mode}
        onChange={(mode) => onChange({ ...value, mode })}
      />
      {uses ? (
        <label className="flex items-center gap-2 pt-1 text-sm text-ink-faint">
          <span className="shrink-0">Starts from</span>
          <input
            name="project-worktree-base"
            value={value.base ?? ''}
            placeholder="Default branch"
            autoComplete="off"
            spellCheck={false}
            aria-invalid={error ? true : undefined}
            onChange={(e) =>
              onChange({ ...value, base: e.currentTarget.value })
            }
            className="h-8 min-w-0 flex-1 rounded-md border border-input bg-transparent px-3 text-sm text-ink shadow-xs outline-none transition duration-(--motion-duration-control) placeholder:text-ink-ghost focus-visible:border-ink-faint focus-visible:ring-3 focus-visible:ring-ring/15 aria-invalid:border-alert/60 pointer-coarse:h-11 pointer-coarse:text-base"
          />
        </label>
      ) : null}
      {error ? (
        <p id={`${ids}-error`} role="alert" className="text-xs text-alert">
          {error}
        </p>
      ) : null}
    </fieldset>
  )
}
