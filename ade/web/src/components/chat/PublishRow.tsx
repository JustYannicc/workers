// Adapted from T3 Code (apps/web/src/components/GitActionsControl.tsx).
// Copyright (c) 2026 T3 Tools Inc. MIT License, see ade/NOTICE.
import {
  ChevronDown,
  ExternalLink,
  LoaderCircle,
  Pencil,
  X,
} from '@iii-workers/icons'
import { useId, useState } from 'react'
import { Button } from '@/components/shadcn/button'
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from '@/components/shadcn/tooltip'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from '@/components/ui/DropdownMenu'
import { IconButton } from '@/components/ui/IconButton'
import { StatusDot } from '@/components/ui/StatusDot'
import { useMediaQuery } from '@/hooks/use-media-query'
import type { Publish } from '@/hooks/use-publish'
import type { PublishNext, PublishStatus } from '@/lib/backend/publish'
import {
  AS_IT_IS,
  bringTogetherTask,
  commits,
  NEXT_LABEL,
  opens,
  type PublishChoice,
  publishRequest,
  questionsOf,
  STEP_LABEL,
  STILL_WORKING,
  whatItDoes,
  whatWasDone,
} from '@/lib/publish'
import { PublishDialog } from './PublishDialog'

const APART = 'Both have new commits'

/** Here and there have moved apart, so nothing can be pushed or taken. */
function isApart({ next, run, error }: Publish): boolean {
  return (
    run?.stop?.code === 'diverged' ||
    (next?.next === 'none' &&
      next.stops.some(({ code }) => code === 'diverged')) ||
    (next?.next === 'pull' && /fast-forward|diverg/i.test(error ?? ''))
  )
}

/** Whether there is anything to do or to say. */
export function hasPublishRow(publish: Publish): boolean {
  const { next, run, waiting, error } = publish
  return (
    (next !== null && next.next !== 'none') ||
    run !== null ||
    waiting !== null ||
    error !== null ||
    isApart(publish)
  )
}

/**
 * What is left to do with the folder's changes, one click for all of it, and
 * how far it is. What a click stands for is on its hover card; where nothing
 * hovers, and where something has to be asked, a dialog says it first.
 */
export function PublishRow({
  publish,
  chat,
  working,
  onAskAgent,
}: {
  publish: Publish
  chat: { path: string; sessionId: string; model: string | null }
  /** An agent is at work in the folder. */
  working: boolean
  onAskAgent?: (text: string, send: boolean) => void
}) {
  const { next, run, last, waiting, error } = publish
  const noHover = useMediaQuery('(hover: none)')
  // The answer the open dialog is about: a newer one must not slip under it.
  const [asked, setAsked] = useState<{
    next: PublishNext
    full: boolean
  } | null>(null)

  const start = (seen: PublishNext, choice: PublishChoice) =>
    publish.start(publishRequest(seen, choice, chat))
  const act = (seen: PublishNext) => {
    if (seen.next === 'pull') publish.pull()
    else if (noHover || questionsOf(seen, last).length > 0)
      setAsked({ next: seen, full: false })
    else start(seen, AS_IT_IS)
  }
  const running = run?.state === 'running'
  const apart = isApart(publish)

  return (
    <div className="flex flex-col gap-1 pr-2 pb-1.5 pl-7">
      {running || waiting ? (
        <p role="status" className="flex items-center gap-2 py-1 text-sm">
          <LoaderCircle
            aria-hidden
            className="size-4 shrink-0 animate-spin text-ink-faint motion-reduce:animate-none"
          />
          {running
            ? STEP_LABEL[run.step]
            : waiting === 'pull'
              ? 'Pulling…'
              : STEP_LABEL.check}
        </p>
      ) : next && next.next !== 'none' ? (
        <NextButton
          next={next}
          working={working}
          onHover={publish.freshen}
          onClick={() => act(next)}
          onFull={
            commits(next) || opens(next, false)
              ? () => setAsked({ next, full: true })
              : undefined
          }
        />
      ) : null}
      {run && !running ? <Outcome run={run} onClose={publish.close} /> : null}
      {error && !apart ? (
        <Problem text={error} onClose={publish.close} />
      ) : null}
      {apart && next ? (
        <Apart
          // The run says it with numbers already.
          said={run?.stop?.code === 'diverged'}
          onAsk={
            onAskAgent
              ? () => onAskAgent(bringTogetherTask(next), false)
              : undefined
          }
        />
      ) : null}
      {asked ? (
        <PublishDialog
          next={asked.next}
          questions={questionsOf(asked.next, last)}
          full={asked.full}
          working={working}
          onClose={() => setAsked(null)}
          onRun={(choice) => {
            setAsked(null)
            start(asked.next, choice)
          }}
        />
      ) : null}
    </div>
  )
}

function NextButton({
  next,
  working,
  onHover,
  onClick,
  onFull,
}: {
  next: PublishNext
  working: boolean
  onHover: () => void
  onClick: () => void
  /** Show everything first; absent where there is nothing to write. */
  onFull?: () => void
}) {
  const about = useId()
  if (next.next === 'none') return null
  const lines = working ? [STILL_WORKING] : whatItDoes(next)
  return (
    <div className="flex items-center gap-1">
      <Tooltip>
        <TooltipTrigger
          delay={0}
          render={
            <Button
              variant="secondary"
              size="sm"
              className="min-w-0"
              // Not `disabled`: it still has to say why.
              aria-disabled={working || undefined}
              aria-describedby={about}
              onPointerEnter={onHover}
              onFocus={onHover}
              onClick={working ? undefined : onClick}
            >
              <span className={working ? 'opacity-50' : undefined}>
                {NEXT_LABEL[next.next]}
              </span>
            </Button>
          }
        />
        <TooltipContent side="bottom" align="start">
          <span className="flex flex-col gap-1 break-words">
            {lines.map((line) => (
              <span key={line}>{line}</span>
            ))}
          </span>
        </TooltipContent>
      </Tooltip>
      <span id={about} className="sr-only">
        {lines.join(' ')}
      </span>
      {onFull && !working ? (
        <DropdownMenu>
          <DropdownMenuTrigger asChild>
            <IconButton
              label="More ways to do it"
              size="sm"
              className="pointer-coarse:size-11"
            >
              <ChevronDown aria-hidden />
            </IconButton>
          </DropdownMenuTrigger>
          <DropdownMenuContent align="start">
            <DropdownMenuItem onSelect={onFull}>
              <Pencil aria-hidden className="size-4 text-ink-faint" />
              {commits(next) ? 'Commit…' : 'Open PR…'}
            </DropdownMenuItem>
          </DropdownMenuContent>
        </DropdownMenu>
      ) : null}
    </div>
  )
}

function CloseButton({ onClose }: { onClose: () => void }) {
  return (
    <IconButton label="Close" size="xs" onClick={onClose}>
      <X aria-hidden />
    </IconButton>
  )
}

/** How a run ended: what was done, its pull request, and what stopped it. */
function Outcome({
  run,
  onClose,
}: {
  run: PublishStatus
  onClose: () => void
}) {
  const [open, setOpen] = useState(false)
  const { stop, pull_request: pr, open_at: page } = run
  const done = whatWasDone(run)
  return (
    <div
      role={stop ? 'alert' : 'status'}
      className="flex items-start gap-2 text-xs text-ink"
    >
      <span className="flex h-4 items-center">
        <StatusDot
          tone={run.state === 'failed' ? 'alert' : stop ? 'warn' : 'ok'}
        />
      </span>
      <div className="flex min-w-0 flex-1 flex-col items-start gap-1 break-words">
        {done || !stop ? <p>{done ?? 'Done'}.</p> : null}
        {stop ? (
          <p className="w-full whitespace-pre-line">{stop.message}</p>
        ) : null}
        {stop?.code === 'changed_meanwhile' ? (
          <p>Look again, and click once more.</p>
        ) : null}
        {pr ? (
          <WebLink url={pr.url} text={`#${pr.number} ${pr.title}`} />
        ) : null}
        {run.open === 'unsupported' && page ? (
          <WebLink url={page} text="Open the pull request on the host's page" />
        ) : null}
        {stop?.output ? (
          <>
            <Button
              variant="ghost"
              size="xs"
              aria-expanded={open}
              onClick={() => setOpen((current) => !current)}
            >
              {open ? 'Hide what the hook said' : 'What the hook said'}
            </Button>
            {open ? (
              <pre className="m-0 max-h-48 w-full overflow-auto font-mono text-xs break-words whitespace-pre-wrap text-ink-faint">
                {stop.output}
              </pre>
            ) : null}
          </>
        ) : null}
      </div>
      <CloseButton onClose={onClose} />
    </div>
  )
}

function Problem({ text, onClose }: { text: string; onClose: () => void }) {
  return (
    <div role="alert" className="flex items-start gap-2 text-xs text-alert">
      <p className="min-w-0 flex-1 break-words whitespace-pre-line">{text}</p>
      <CloseButton onClose={onClose} />
    </div>
  )
}

function Apart({ said, onAsk }: { said: boolean; onAsk?: () => void }) {
  const [asked, setAsked] = useState(false)
  return (
    <div className="flex flex-wrap items-center gap-2 text-xs text-ink">
      {said ? null : <span>{APART}.</span>}
      {onAsk ? (
        <Button
          variant="secondary"
          size="xs"
          onClick={() => {
            onAsk()
            setAsked(true)
          }}
        >
          Ask the agent
        </Button>
      ) : null}
      {asked ? (
        <span role="status" className="text-ink-faint">
          It's in the composer. Read it, then send.
        </span>
      ) : null}
    </div>
  )
}

/** Only ever a web page: the address comes from a host. */
function WebLink({ url, text }: { url: string; text: string }) {
  if (!/^https?:\/\//i.test(url)) return null
  return (
    <a
      href={url}
      target="_blank"
      rel="noopener noreferrer"
      className="inline-flex max-w-full items-baseline gap-1 text-primary underline-offset-4 hover:underline"
    >
      <span className="min-w-0 break-words">{text}</span>
      <ExternalLink aria-hidden className="size-3 shrink-0 self-center" />
    </a>
  )
}
