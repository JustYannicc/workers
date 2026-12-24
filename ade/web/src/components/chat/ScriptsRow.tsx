import uiClasses from '@iii-dev/console-ui/ui-classes'
import { ChevronDown, Pencil, Play, Plus } from '@iii-workers/icons'
import { useEffect, useState } from 'react'
import { requestProjectDialog } from '@/components/projects/project-dialog-request'
import { Button } from '@/components/shadcn/button'
import { AnsiText } from '@/components/ui/AnsiText'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from '@/components/ui/DropdownMenu'
import { IconButton } from '@/components/ui/IconButton'
import type { ChatScripts } from '@/hooks/use-chat-scripts'
import type { RunningServer } from '@/lib/backend/servers'
import { useOpenServer } from '@/lib/open-server'
import { lastLines, readJob } from '@/lib/script-jobs'
import { isOpen, isRunning, type ScriptRun } from '@/lib/script-runs'
import { TRAY_LINGER_MS } from './background/background-items'
import { useClock } from './background/use-clock'
import { Row } from './context-panel-parts'
import { ScriptItems } from './ScriptMenuItems'
import { ScriptRunRow } from './ScriptRuns'

/** How often the output of a running script is read, while it is open. */
export const OUTPUT_EVERY_MS = 2_000

/**
 * The project's scripts in the side panel: the main one a click away, the
 * others behind the arrow, and what runs, the same runs as above the
 * composer, with the port of a server it started and its output.
 */
export function ScriptsRow({
  scripts,
  servers,
  active,
}: {
  scripts: ChatScripts
  /** The running servers; a script's are found by its job. */
  servers: readonly RunningServer[]
  /** The panel is in sight. */
  active: boolean
}) {
  const { project, main, runs, run } = scripts
  const now = useClock(
    active && runs.some((r) => isRunning(r) || r.state === 'finished'),
  )
  const edit = () =>
    void requestProjectDialog({ mode: 'edit', projectId: project.id })
  if (!main)
    return (
      <Row
        icon={<Plus aria-hidden />}
        label="Add a script"
        title={`Opens the settings of ${project.name}`}
        onActivate={edit}
      />
    )
  const shown = runs.filter(
    (r) => r.state !== 'finished' || now - (r.endedAtMs ?? 0) < TRAY_LINGER_MS,
  )
  const mainRun = runs.find((r) => r.scriptId === main.id && isOpen(r))
  return (
    <>
      <div className="flex items-center gap-0.5">
        <Row
          icon={<Play aria-hidden />}
          label={main.name}
          ariaLabel={
            mainRun
              ? `${main.name} ${isRunning(mainRun) ? 'is running' : 'waits for you'}`
              : `Run ${main.name}`
          }
          title={main.command}
          className="min-w-0 flex-1"
          aria-disabled={mainRun !== undefined || undefined}
          onActivate={mainRun ? undefined : () => run(main)}
          meta={
            mainRun ? (
              <span className={uiClasses.treeItemMeta}>
                {isRunning(mainRun) ? 'running' : 'waits for you'}
              </span>
            ) : null
          }
        />
        <DropdownMenu>
          <DropdownMenuTrigger asChild>
            <IconButton
              label="All scripts"
              size="sm"
              className="pointer-coarse:size-11"
            >
              <ChevronDown aria-hidden />
            </IconButton>
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end">
            <ScriptItems scripts={scripts} />
            <DropdownMenuSeparator />
            <DropdownMenuItem onSelect={edit}>
              <Pencil aria-hidden className="size-4 text-ink-faint" />
              Edit scripts
            </DropdownMenuItem>
          </DropdownMenuContent>
        </DropdownMenu>
      </div>
      {shown.length > 0 ? (
        <ul className="flex flex-col">
          {shown.map((r) => (
            <ScriptRunRow key={r.jobId} run={r} now={now}>
              {isRunning(r) ? (
                <RunningExtras
                  run={r}
                  active={active}
                  servers={servers.filter((s) => s.job_id === r.jobId)}
                />
              ) : null}
            </ScriptRunRow>
          ))}
        </ul>
      ) : null}
    </>
  )
}

/** The ports a running script listens on, and what it prints. */
function RunningExtras({
  run,
  servers,
  active,
}: {
  run: ScriptRun
  servers: readonly RunningServer[]
  active: boolean
}) {
  const [open, setOpen] = useState(false)
  const output = useOutput(run.jobId, open && active)
  const { open: openServer, hint, error } = useOpenServer()
  return (
    <div className="flex flex-col gap-1 pb-1 pl-6">
      <div className="flex flex-wrap gap-1">
        {servers.map(({ id, port, url }) => (
          <Button
            key={id}
            variant="secondary"
            size="xs"
            className="pointer-coarse:h-control-touch"
            aria-label={`Open ${run.name} on ${port}`}
            title={hint}
            onClick={(event) => openServer(url, event)}
            onAuxClick={(event) => openServer(url, event)}
          >
            {port}
          </Button>
        ))}
        <Button
          variant="ghost"
          size="xs"
          className="pointer-coarse:h-control-touch"
          aria-expanded={open}
          aria-label={`Output of ${run.name}`}
          onClick={() => setOpen((current) => !current)}
        >
          {open ? 'Hide output' : 'Show output'}
        </Button>
      </div>
      {error ? (
        <p role="alert" className="text-xs break-words text-alert">
          {error}
        </p>
      ) : null}
      {open ? (
        <pre className="m-0 max-h-48 overflow-auto font-mono text-xs break-words whitespace-pre-wrap text-ink-faint">
          {output ? <AnsiText text={output} /> : 'Nothing printed yet.'}
        </pre>
      ) : null}
    </div>
  )
}

/** The last lines of a running job, read again while `on`. */
function useOutput(jobId: string, on: boolean): string {
  const [output, setOutput] = useState('')
  useEffect(() => {
    if (!on) return
    let over = false
    let timer: ReturnType<typeof setTimeout> | undefined
    const read = async () => {
      // A read that failed leaves the lines as they are.
      const job = await readJob(jobId).catch(() => null)
      if (over) return
      if (job)
        setOutput(
          lastLines([job.stdout, job.stderr].filter(Boolean).join('\n')),
        )
      timer = setTimeout(read, OUTPUT_EVERY_MS)
    }
    void read()
    return () => {
      over = true
      clearTimeout(timer)
    }
  }, [jobId, on])
  return output
}
