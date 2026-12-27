/**
 * A comment on lines of a `FileDiff`, chosen with the plus beside a number or
 * by their numbers, and its form. Where it goes is the page's business.
 */

import { MessageSquarePlus } from '@iii-workers/icons'
import type {
  FileContents,
  FileDiffOptions,
  FileDiff as Renderer,
  SelectedLineRange,
} from '@pierre/diffs'
import {
  type ReactNode,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  useSyncExternalStore,
} from 'react'
import { Button } from '@/components/shadcn/button'
import { Input } from '@/components/shadcn/input'
import { Textarea } from '@/components/shadcn/textarea'
import { KeyCombo } from '@/components/ui/KeyCombo'
import { Checkbox } from './Checkbox'
import { findLines, linesAt, linesOf } from './file-diff-lines'

/** A comment somebody wrote on lines of the diff. */
export interface FileDiffComment {
  /** Whose numbers `first` and `last` are: the old or the new file's. */
  side: 'old' | 'new'
  /** 1-based, inclusive; where the lines are now, if they have moved. */
  first: number
  last: number
  /** What the lines said when they were chosen. */
  lines: string[]
  /** The file has changed since, and no longer says that. */
  changed: boolean
  comment: string
}

/** Lets a person comment on lines of the diff. */
export interface FileDiffCommenting {
  /**
   * Names this diff among all of the console's. What is half written is kept
   * under it while the diff is not on screen, until the page reloads.
   */
  draftKey: string
  /**
   * "Add to chat" was pressed. Answers nothing once the comment is added, or
   * else what to tell the person: the form says it and keeps the comment.
   */
  onAdd(
    comment: FileDiffComment,
  ): string | undefined | Promise<string | undefined>
}

interface Draft extends Omit<FileDiffComment, 'changed'> {
  /** The line the form opened under, where it stays; none above the diff. */
  at?: number
  /** What `onAdd` answered, until something is changed. */
  answer?: string
}

/** In memory only, as the text may quote something secret. */
const drafts = new Map<string, Draft>()
const listeners = new Set<() => void>()

const subscribe = (listener: () => void) => {
  listeners.add(listener)
  return () => void listeners.delete(listener)
}

const rendererSide = (side?: 'old' | 'new') =>
  side === 'old' ? 'deletions' : 'additions'

/**
 * Marks the draft's lines, and says whether the one its form is under is drawn.
 * Selecting them in the renderer would hold the plus at their end, away from
 * every other line.
 */
function markLines(
  container: HTMLElement,
  renderer: Pick<Renderer<undefined>, 'getLineIndex'>,
  draft?: Draft,
): boolean {
  const side = rendererSide(draft?.side)
  // Not a number for a line that isn't there: no row is it, or beyond it.
  const rowOf = (line = 0) => {
    const row = line > 0 ? renderer.getLineIndex(line, side)?.[0] : undefined
    return row ?? Number.NaN
  }
  const first = rowOf(draft?.first)
  const last = rowOf(draft?.last)
  const at = rowOf(draft?.at)
  const other = draft?.side === 'old' ? 'change-addition' : 'change-deletion'
  let drawn = false
  for (const part of container.shadowRoot?.querySelectorAll<HTMLElement>(
    '[data-line-index]',
  ) ?? []) {
    const row = Number.parseInt(part.dataset.lineIndex ?? '', 10)
    drawn ||= row === at
    part.toggleAttribute(
      'data-selected-line',
      row >= first && row <= last && part.dataset.lineType !== other,
    )
  }
  return drawn
}

export function useDiffComment(
  /** Undefined where nobody can comment: nothing is changed then. */
  commenting: FileDiffCommenting | undefined,
  oldFile: FileContents,
  newFile: FileContents,
  options: FileDiffOptions<undefined>,
) {
  const active = commenting !== undefined
  const key = commenting?.draftKey ?? ''
  const read = () => drafts.get(key)
  const kept = useSyncExternalStore(subscribe, read, read)
  const keep = (next?: Draft) => {
    if (next) drafts.set(key, next)
    else drafts.delete(key)
    for (const listener of listeners) listener()
  }

  // Lines were put in or taken out above: the comment goes along.
  const contents = kept?.side === 'old' ? oldFile.contents : newFile.contents
  const found = kept ? findLines(contents, kept.first, kept.lines) : null
  const moved = kept && found !== null ? found - kept.first : 0
  const draft = kept && {
    ...kept,
    first: kept.first + moved,
    last: kept.last + moved,
    at: kept.at && kept.at + moved,
  }

  // Line 0 is above the diff, for a form whose line is folded or gone. It stays
  // the same element there, so it keeps the caret.
  const [drawn, setDrawn] = useState(true)
  const lineNumber = (drawn && draft?.at) || 0
  const present = newFile.contents === '' ? 'old' : 'new'
  const side = draft && rendererSide(lineNumber ? draft.side : present)
  const lineAnnotations = useMemo(
    () => (side ? [{ side, lineNumber }] : []),
    [side, lineNumber],
  )

  const form = useRef<HTMLFieldSetElement>(null)
  const starter = useRef<HTMLButtonElement>(null)
  // Once the renderer has put the form in its place.
  const focusOn = (field: 'input' | 'textarea') =>
    requestAnimationFrame(() => form.current?.querySelector(field)?.focus())

  const choose = (to: Pick<Draft, 'side' | 'first' | 'last' | 'at'>) => {
    const { contents } = to.side === 'old' ? oldFile : newFile
    const lines = linesAt(contents, to.first, to.last)
    // Other lines for a form that is open keep what is written in it.
    keep({ comment: '', ...draft, ...to, lines, answer: undefined })
  }

  const drawing = useRef<[HTMLElement, Renderer<undefined>] | null>(null)
  const mark = () => {
    if (drawing.current) setDrawn(markLines(...drawing.current, draft))
  }
  useLayoutEffect(mark)

  // The renderer draws everything again when an option is another one, so its
  // callbacks stay the same and look up the newest here.
  const latest = useRef({ choose, focusOn, mark })
  latest.current = { choose, focusOn, mark }
  const commentOptions = useMemo<FileDiffOptions<undefined>>(() => {
    if (!active) return options
    let chosen: SelectedLineRange | null = null
    const follow = (range: SelectedLineRange | null) => {
      // The numbers are of one version of the file, so lines of the other one
      // don't take the end along.
      if (!range?.endSide) chosen = range
    }
    return {
      ...options,
      enableGutterUtility: true,
      onLineSelectionStart: follow,
      onLineSelectionChange: follow,
      onGutterUtilityClick() {
        // It would hold the plus here, as `markLines` says.
        drawing.current?.[1].setSelectedLines(null)
        if (!chosen) return
        const { start, end } = chosen
        const [first, last] = [start, end].sort((a, b) => a - b)
        const side = chosen.side === 'deletions' ? 'old' : 'new'
        latest.current.choose({ side, first, last, at: last })
        latest.current.focusOn('textarea')
      },
      onPostRender(container, renderer, phase) {
        options.onPostRender?.(container, renderer, phase)
        drawing.current = phase === 'unmount' ? null : [container, renderer]
        latest.current.mark()
      },
    }
  }, [active, options])

  if (!commenting)
    return { options, diffProps: {}, frame: (diff: ReactNode) => diff }

  const blank = !draft?.comment.trim()
  const missing = draft?.lines.length === 0
  const waits = blank || missing
  const changed = found === null
  const note =
    draft?.answer ??
    (missing
      ? `Choose from lines 1 to ${linesOf(contents).length}.`
      : changed && 'These lines have changed. They are quoted as they were.')
  const add = async () => {
    if (!draft || waits) return
    const { at: _, answer: __, ...rest } = draft
    const comment = rest.comment.trim()
    const answer = await commenting.onAdd({ ...rest, comment, changed })
    keep(answer ? { ...draft, answer } : undefined)
  }
  const close = () => {
    keep()
    starter.current?.focus({ preventScroll: true })
  }

  return {
    options: commentOptions,
    diffProps: {
      lineAnnotations,
      renderAnnotation: () =>
        draft && (
          <fieldset
            ref={form}
            aria-label={`Comment on ${newFile.name}`}
            className="mx-3 my-2 flex min-w-0 flex-col gap-1.5 whitespace-normal rounded-lg border border-border bg-panel p-3 font-sans text-body text-ink"
            onKeyDown={(event) => {
              // Not the Escape or Enter of an input method.
              if (event.nativeEvent.isComposing) return
              const { key, metaKey, ctrlKey } = event
              if (key === 'Escape') {
                event.stopPropagation()
                // Never what was written.
                if (blank) close()
              } else if (key === 'Enter' && (metaKey || ctrlKey)) void add()
              else return
              event.preventDefault()
            }}
          >
            <div className="flex flex-wrap items-center gap-1.5 text-xs text-ink-faint">
              {(['first', 'last'] as const).map((end) => (
                // biome-ignore lint/a11y/noLabelWithoutControl: the Input is one
                <label key={end} className="flex items-center gap-1.5">
                  {end === 'first' ? 'From line' : 'to line'}
                  <Input
                    type="number"
                    className="h-7 w-20"
                    value={draft[end] || ''}
                    onChange={(event) => {
                      const line = Number.parseInt(event.target.value, 10) || 0
                      choose({ ...draft, [end]: line })
                    }}
                  />
                </label>
              ))}
              {oldFile.contents !== '' && newFile.contents !== '' ? (
                <Checkbox
                  label="of the old version"
                  checked={draft.side === 'old'}
                  onChange={({ currentTarget: { checked } }) =>
                    choose({ ...draft, side: checked ? 'old' : 'new' })
                  }
                />
              ) : null}
            </div>
            <Textarea
              value={draft.comment}
              aria-label="Comment"
              placeholder="Write a comment…"
              dir="auto"
              onChange={({ target: { value: comment } }) =>
                keep({ ...draft, comment, answer: undefined })
              }
            />
            <p role="status" className="text-xs text-warn">
              {note}
            </p>
            <div className="flex flex-wrap items-center justify-end gap-1.5">
              <span className="mr-auto text-meta text-ink-ghost">
                <KeyCombo binding="mod+enter" /> to add
              </span>
              <Button size="sm" variant="ghost" onClick={close}>
                {blank ? 'Cancel' : 'Discard'}
              </Button>
              <Button size="sm" disabled={waits} onClick={() => void add()}>
                Add to chat
              </Button>
            </div>
          </fieldset>
        ),
    },
    frame: (diff: ReactNode) => (
      <div className="flex min-w-0 flex-1 flex-col">
        <div className="border-b border-border bg-panel px-1.5 py-1 font-sans">
          <Button
            ref={starter}
            size="sm"
            variant="ghost"
            onClick={() => {
              if (!draft) choose({ side: present, first: 0, last: 0 })
              focusOn('input')
            }}
          >
            <MessageSquarePlus aria-hidden />
            Comment on lines
          </Button>
        </div>
        {diff}
      </div>
    ),
  }
}
