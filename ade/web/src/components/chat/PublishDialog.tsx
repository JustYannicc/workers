// Adapted from T3 Code (apps/web/src/components/GitActionsControl.tsx).
// Copyright (c) 2026 T3 Tools Inc. MIT License, see ade/NOTICE.
import { type ReactNode, useId, useState } from 'react'
import { Button } from '@/components/shadcn/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/shadcn/dialog'
import { Input } from '@/components/shadcn/input'
import { RadioGroup, RadioGroupItem } from '@/components/shadcn/radio-group'
import { Textarea } from '@/components/shadcn/textarea'
import { Checkbox } from '@/components/ui/Checkbox'
import type { Allow, PublishNext, Stop } from '@/lib/backend/publish'
import {
  applies,
  commits,
  NEXT_LABEL,
  opens,
  type PublishChoice,
  STILL_WORKING,
  whatItDoes,
} from '@/lib/publish'
import { keepPublishDraft, publishDraftOf } from '@/lib/publish-drafts'

/**
 * Everything to decide before a run, all at once: which branch, which files,
 * and a yes to each thing that would stop it. `full` shows what is committed
 * and lets the person write the texts themselves. What it says is about
 * `next` as it was when it opened.
 */
export function PublishDialog({
  next,
  questions,
  full,
  working,
  onRun,
  onClose,
}: {
  next: PublishNext
  questions: readonly Stop[]
  full: boolean
  /** An agent began to work in the folder: it can't start now. */
  working: boolean
  onRun: (choice: PublishChoice) => void
  onClose: () => void
}) {
  const { root, changes } = next
  const stop = (code: Allow) => questions.find((asked) => asked.code === code)
  const onMain = stop('default_branch')
  const secrets = stop('sensitive_files')?.files ?? []
  const asksForSecrets = stop('sensitive_files') !== undefined
  // Past the first 200 no names came, so none can be left out.
  const allNamed = changes.files.length === changes.count
  const others = changes.files.filter((file) => !secrets.includes(file))
  const [newBranch, setNewBranch] = useState(onMain !== undefined)
  const [picked, setPicked] = useState<ReadonlySet<string>>(
    () => new Set(allNamed && others.length > 0 ? others : changes.files),
  )
  const [secretsToo, setSecretsToo] = useState(false)
  const [yes, setYes] = useState<ReadonlySet<Allow>>(new Set())
  const [texts, setTexts] = useState(() => publishDraftOf(root))
  const type = (change: Partial<typeof texts>) => {
    const now = { ...texts, ...change }
    setTexts(now)
    keepPublishDraft(root, now)
  }

  const canLeaveOut = allNamed && others.length > 0
  const withSecret = secrets.some((file) => picked.has(file)) || !allNamed
  // Named or picked, a secret goes in only after its own yes.
  const needsSecretYes = asksForSecrets && commits(next) && withSecret
  const ticks = (
    ['new_address', 'others_commits', 'unexpected_files'] as const
  ).flatMap((code) => {
    const asked = stop(code)
    return asked && applies(asked, next, newBranch) ? [{ code, asked }] : []
  })
  const ready =
    !working &&
    (!commits(next) || picked.size > 0) &&
    (!needsSecretYes || secretsToo) &&
    ticks.every(({ code }) => yes.has(code))

  const run = () => {
    const allow: Allow[] = ticks.map(({ code }) => code)
    if (onMain && !newBranch) allow.push('default_branch')
    if (needsSecretYes) allow.push('sensitive_files')
    onRun({
      ...texts,
      onNewBranch: newBranch,
      allow,
      files:
        commits(next) && picked.size < changes.files.length
          ? changes.files.filter((file) => picked.has(file))
          : undefined,
    })
  }
  const pick = (file: string, on: boolean) =>
    setPicked((current) => {
      const now = new Set(current)
      if (on) now.add(file)
      else now.delete(file)
      return now
    })
  const opensOne = opens(next, newBranch)
  const word =
    next.next === 'none' || next.next === 'pull'
      ? 'Go on'
      : newBranch && onMain
        ? NEXT_LABEL[commits(next) ? 'commit_push_open' : 'push_open']
        : NEXT_LABEL[next.next]
  const files = picked.size

  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent className="flex max-h-[85dvh] flex-col">
        <DialogHeader>
          <DialogTitle>{full ? 'Commit' : `${word}?`}</DialogTitle>
          <DialogDescription render={<div />}>
            {whatItDoes(
              {
                ...next,
                changes: {
                  ...changes,
                  count: allNamed ? files : changes.count,
                },
              },
              newBranch,
            ).map((line) => (
              <p key={line} className="break-words">
                {line}
              </p>
            ))}
          </DialogDescription>
        </DialogHeader>
        <div className="-mx-1 flex min-h-0 flex-col gap-4 overflow-y-auto px-1">
          {onMain ? (
            <Question text={onMain.message}>
              <Choice
                label="Branch"
                value={newBranch ? 'new' : 'main'}
                onChange={(value) => setNewBranch(value === 'new')}
                options={[
                  ['new', 'On a new branch'],
                  [
                    'main',
                    `${commits(next) ? 'Commit and push' : 'Push'} to ${next.branch ?? 'it'}`,
                  ],
                ]}
              />
            </Question>
          ) : null}
          {full && commits(next) ? (
            <FileList
              next={next}
              secrets={secrets}
              picked={picked}
              canLeaveOut={allNamed}
              onPick={pick}
            />
          ) : null}
          {asksForSecrets && commits(next) && (!full || withSecret) ? (
            <Question text={stop('sensitive_files')?.message ?? ''}>
              {full ? null : <Names files={secrets} />}
              {canLeaveOut && !full ? (
                <Choice
                  label="These files"
                  value={secretsToo ? 'in' : 'out'}
                  onChange={(value) => {
                    const on = value === 'in'
                    setSecretsToo(on)
                    setPicked(new Set(on ? changes.files : others))
                  }}
                  options={[
                    ['out', 'Leave them out'],
                    ['in', 'Commit them too'],
                  ]}
                />
              ) : (
                <Checkbox
                  checked={secretsToo}
                  onChange={(event) => setSecretsToo(event.target.checked)}
                  label="Commit them anyway"
                />
              )}
            </Question>
          ) : null}
          {ticks.map(({ code, asked }) => (
            <Question key={code} text={asked.message}>
              {code === 'unexpected_files' ? (
                <Names files={asked.files ?? []} />
              ) : null}
              <Checkbox
                checked={yes.has(code)}
                onChange={(event) => {
                  const now = new Set(yes)
                  if (event.target.checked) now.add(code)
                  else now.delete(code)
                  setYes(now)
                }}
                label={
                  {
                    new_address: `Push to ${asked.address ?? 'this address'}`,
                    others_commits: 'Push on top of them',
                    unexpected_files: 'Push them all the same',
                  }[code]
                }
              />
            </Question>
          ))}
          {full && commits(next) ? (
            <Text
              label="Commit message"
              value={texts.message}
              onChange={(message) => type({ message })}
            />
          ) : null}
          {full && opensOne ? (
            <>
              <Text
                label="Title of the pull request"
                line
                value={texts.title}
                onChange={(title) => type({ title })}
              />
              <Text
                label="Text of the pull request"
                value={texts.body}
                onChange={(body) => type({ body })}
              />
            </>
          ) : null}
        </div>
        {working ? (
          <p role="status" className="text-sm text-ink-faint">
            {STILL_WORKING}
          </p>
        ) : null}
        <DialogFooter>
          <Button variant="secondary" onClick={onClose}>
            Cancel
          </Button>
          <Button disabled={!ready} onClick={run}>
            {word}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

function Question({ text, children }: { text: string; children: ReactNode }) {
  return (
    <div className="flex flex-col gap-2 text-sm">
      <p className="break-words text-ink">{text}</p>
      {children}
    </div>
  )
}

function Names({ files }: { files: readonly string[] }) {
  return (
    <ul className="max-h-48 list-disc overflow-y-auto pl-5 font-mono text-xs break-all">
      {files.map((file) => (
        <li key={file}>{file}</li>
      ))}
    </ul>
  )
}

function Choice({
  label,
  value,
  options,
  onChange,
}: {
  label: string
  value: string
  options: readonly (readonly [string, string])[]
  onChange: (value: string) => void
}) {
  const id = useId()
  return (
    <RadioGroup
      aria-label={label}
      value={value}
      onValueChange={(next) => onChange(String(next))}
    >
      {options.map(([key, text]) => (
        <div key={key} className="flex min-h-8 items-center gap-2">
          <RadioGroupItem value={key} aria-labelledby={`${id}-${key}`} />
          {/* biome-ignore lint/a11y/noStaticElementInteractions: the radio beside it is the control; this only makes its words clickable */}
          {/* biome-ignore lint/a11y/useKeyWithClickEvents: the radio takes the keys */}
          <span
            id={`${id}-${key}`}
            className="min-w-0 flex-1 break-words"
            onClick={() => onChange(key)}
          >
            {text}
          </span>
        </div>
      ))}
    </RadioGroup>
  )
}

function FileList({
  next: { changes },
  secrets,
  picked,
  canLeaveOut,
  onPick,
}: {
  next: PublishNext
  secrets: readonly string[]
  picked: ReadonlySet<string>
  canLeaveOut: boolean
  onPick: (file: string, on: boolean) => void
}) {
  return (
    <fieldset className="flex min-w-0 flex-col gap-1 text-sm">
      <legend className="mb-1 font-medium">
        {canLeaveOut
          ? `${picked.size} of ${changes.count} files`
          : `${changes.count} files`}
      </legend>
      <div className="flex max-h-48 flex-col overflow-y-auto rounded-md border border-border px-2 py-1">
        {changes.files.map((file) => (
          <Checkbox
            key={file}
            checked={picked.has(file)}
            disabled={!canLeaveOut}
            onChange={(event) => onPick(file, event.target.checked)}
            label={
              <span className="flex min-w-0 items-baseline gap-2">
                <span className="min-w-0 font-mono text-xs break-all">
                  {file}
                </span>
                {secrets.includes(file) ? (
                  <span className="shrink-0 text-xs text-warn">
                    may be a secret
                  </span>
                ) : null}
              </span>
            }
          />
        ))}
      </div>
      {canLeaveOut ? null : (
        <p className="text-xs text-ink-faint">
          More than {changes.files.length} files changed, so none can be left
          out here. The IDE's Source control can.
        </p>
      )}
    </fieldset>
  )
}

function Text({
  label,
  line = false,
  value,
  onChange,
}: {
  label: string
  line?: boolean
  value: string
  onChange: (value: string) => void
}) {
  const id = useId()
  const props = {
    id,
    value,
    placeholder: 'Leave it empty to have it written',
  }
  return (
    <div className="flex flex-col gap-1.5 text-sm">
      <label htmlFor={id} className="font-medium">
        {label}
      </label>
      {line ? (
        <Input {...props} onChange={(event) => onChange(event.target.value)} />
      ) : (
        <Textarea
          {...props}
          className="max-h-48"
          onChange={(event) => onChange(event.target.value)}
        />
      )}
    </div>
  )
}
