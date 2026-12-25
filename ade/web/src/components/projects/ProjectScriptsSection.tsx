import { Plus, X } from '@iii-workers/icons'
import { useId } from 'react'
import { Button } from '@/components/shadcn/button'
import { Checkbox } from '@/components/shadcn/checkbox'
import { Input } from '@/components/shadcn/input'
import { Textarea } from '@/components/shadcn/textarea'
import { IconButton } from '@/components/ui/IconButton'
import {
  newProjectScript,
  PROJECT_DIR_ENV,
  PROJECT_SCRIPTS_MAX,
  type ProjectScript,
  SCRIPT_COMMAND_MAX,
  SCRIPT_NAME_MAX,
  WORKTREE_DIR_ENV,
  withDoneScript,
  withSetupScript,
} from '@/lib/project-scripts'

/**
 * The project dialog's "Scripts": commands to run in a chat's folder, one of
 * them in each new worktree. The dialog keeps the draft and sends the whole
 * list (`scripts`) when it changed.
 */
export function ProjectScriptsSection({
  value,
  onChange,
  whenDone,
  error,
}: {
  value: readonly ProjectScript[]
  onChange: (next: ProjectScript[]) => void
  /** The harness runs a script when a chat is archived. */
  whenDone: boolean
  error?: string
}) {
  const ids = useId()
  const patch = (id: string, change: Partial<ProjectScript>) =>
    onChange(
      value.map((script) =>
        script.id === id ? { ...script, ...change } : script,
      ),
    )
  return (
    <fieldset
      data-project-scripts=""
      aria-describedby={error ? `${ids}-error` : `${ids}-help`}
      className="flex min-w-0 flex-col gap-2"
    >
      <legend className="mb-2 text-sm font-medium text-ink">Scripts</legend>
      <p id={`${ids}-help`} className="text-xs text-ink-faint">
        Run one from the folder's menu in a chat's side panel. A command finds
        the project's folder in <code>{`$${PROJECT_DIR_ENV}`}</code> and the
        worktree's in <code>{`$${WORKTREE_DIR_ENV}`}</code>.
      </p>
      {value.length > 0 ? (
        <ul className="flex flex-col divide-y divide-border overflow-hidden rounded-lg border border-border">
          {value.map((script) => {
            const name = script.name.trim() || 'this script'
            return (
              <li
                key={script.id}
                data-project-script={script.id}
                className="flex flex-col gap-2 p-3"
              >
                <div className="flex items-center gap-2">
                  <Input
                    name="script-name"
                    aria-label="Script name"
                    value={script.name}
                    placeholder="Check"
                    maxLength={SCRIPT_NAME_MAX}
                    autoComplete="off"
                    onChange={(e) =>
                      patch(script.id, { name: e.currentTarget.value })
                    }
                  />
                  <IconButton
                    label={`Remove ${name}`}
                    tooltip="Remove script"
                    onClick={() =>
                      onChange(value.filter((s) => s.id !== script.id))
                    }
                  >
                    <X aria-hidden className="size-4" />
                  </IconButton>
                </div>
                <Textarea
                  name="script-command"
                  aria-label={`Command of ${name}`}
                  value={script.command}
                  placeholder="pnpm test"
                  maxLength={SCRIPT_COMMAND_MAX}
                  autoComplete="off"
                  autoCapitalize="off"
                  spellCheck={false}
                  rows={1}
                  onChange={(e) =>
                    patch(script.id, { command: e.currentTarget.value })
                  }
                />
                <ScriptCheck
                  id={`${ids}-${script.id}-run`}
                  label="Run in each new worktree"
                  name={`Run ${name} in each new worktree`}
                  checked={script.on_worktree_create === true}
                  onChange={(on) =>
                    onChange(withSetupScript(value, script.id, on))
                  }
                />
                {script.on_worktree_create ? (
                  <ScriptCheck
                    id={`${ids}-${script.id}-wait`}
                    label="Wait for it before the agent starts"
                    name={`Wait for ${name} before the agent starts`}
                    checked={script.wait === true}
                    onChange={(wait) => patch(script.id, { wait })}
                  />
                ) : null}
                {whenDone ? (
                  <ScriptCheck
                    id={`${ids}-${script.id}-done`}
                    label="Run in a chat's worktree when it is archived"
                    name={`Run ${name} when a chat is archived`}
                    checked={script.on_done === true}
                    onChange={(on) =>
                      onChange(withDoneScript(value, script.id, on))
                    }
                  />
                ) : null}
              </li>
            )
          })}
        </ul>
      ) : null}
      {value.length < PROJECT_SCRIPTS_MAX ? (
        <Button
          type="button"
          variant="ghost"
          className="self-start"
          onClick={() => onChange([...value, newProjectScript()])}
        >
          <Plus aria-hidden />
          Add script
        </Button>
      ) : null}
      {error ? (
        <p id={`${ids}-error`} role="alert" className="text-xs text-alert">
          {error}
        </p>
      ) : null}
    </fieldset>
  )
}

function ScriptCheck({
  id,
  label,
  name,
  checked,
  onChange,
}: {
  id: string
  label: string
  /** The accessible name: which script it is about. */
  name: string
  checked: boolean
  onChange: (on: boolean) => void
}) {
  return (
    <div className="flex items-center gap-2.5 text-sm text-foreground">
      <Checkbox
        id={id}
        aria-label={name}
        checked={checked}
        onCheckedChange={(on) => onChange(on === true)}
      />
      <label htmlFor={id}>{label}</label>
    </div>
  )
}
