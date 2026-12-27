/**
 * A comment on some lines of a `FileDiff`: choosing the lines, with the plus
 * beside a line number or with the keyboard, and the form under them. Where
 * the comment goes is the page's (`FileDiffCommenting`).
 */

import { MessageSquarePlus, TriangleAlert } from '@iii-workers/icons'
import {
  type FileContents,
  type FileDiffOptions,
  parseDiffFromFile,
  type SelectedLineRange,
} from '@pierre/diffs'
import type { DiffBasePropsReact } from '@pierre/diffs/react'
import {
  type KeyboardEvent,
  type ReactNode,
  type RefObject,
  useEffect,
  useMemo,
  useRef,
  useState,
  useSyncExternalStore,
} from 'react'
import { Button } from '@/components/shadcn/button'
import { Textarea } from '@/components/shadcn/textarea'
import { KeyCombo } from '@/components/ui/KeyCombo'
import {
  type DiffLines,
  type DiffRow,
  linesAt,
  linesOfSelection,
  lineWords,
  rangeOf,
  rowsOf,
} from './file-diff-lines'

/** A comment somebody wrote on lines of the diff. */
export interface FileDiffComment {
  /** Whose numbers `first` and `last` are: the old file's for removed lines. */
  side: 'old' | 'new'
  /** 1-based, inclusive. */
  first: number
  last: number
  /** What the lines said when they were chosen. */
  lines: string[]
  /** The file has changed since, and they no longer say that. */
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
  /** "Add to chat" was pressed. `false` keeps the form and what is in it. */
  onAdd(comment: FileDiffComment): boolean | Promise<boolean>
}

type Draft = Omit<FileDiffComment, 'changed'>

/** In memory only, as the text may quote something secret. */
const drafts = new Map<string, Draft>()
const listeners = new Set<() => void>()

function keepDraft(key: string, draft: Draft | null) {
  if (draft) drafts.set(key, draft)
  else drafts.delete(key)
  for (const listener of listeners) listener()
}

function subscribe(listener: () => void) {
  listeners.add(listener)
  return () => {
    listeners.delete(listener)
  }
}

/** Lines being chosen with the keyboard. */
interface Chosen {
  /** The diff they are in: another one ends it. */
  rows: () => DiffRow[]
  /** Where it began; Shift moves only the other end. */
  from: number
  at: number
}

function rangeOfRows(rows: readonly DiffRow[], { from, at }: Chosen) {
  // An unchanged line stands on the new side.
  const place = ({ old = 0, new: now }: DiffRow) =>
    now === undefined
      ? { line: old, side: 'deletions' as const }
      : { line: now, side: 'additions' as const }
  const start = place(rows[from])
  const end = place(rows[at])
  return {
    start: start.line,
    side: start.side,
    end: end.line,
    endSide: end.side,
  }
}

const COMMENT_CSS = `
        /* Lines chosen with the keyboard stop short of the bar on top. */
        [data-line] {
          scroll-margin-block: 56px;
        }
        /* The plus is as small as a line; a finger needs more. */
        @media (pointer: coarse) {
          [data-utility-button]::before {
            inset: -12px;
          }
        }
      `

export function useDiffComment(
  /** Undefined where nobody can comment: nothing is changed then. */
  commenting: FileDiffCommenting | undefined,
  {
    oldFile,
    newFile,
    options,
  }: {
    oldFile: FileContents
    newFile: FileContents
    options: FileDiffOptions<undefined>
  },
): {
  options: FileDiffOptions<undefined>
  diffProps: Pick<
    DiffBasePropsReact<undefined>,
    'selectedLines' | 'lineAnnotations' | 'renderAnnotation'
  >
  /** Another one when the renderer has to start afresh. */
  diffKey?: string
  /** Puts the controls, and a form whose lines aren't shown, over the diff. */
  frame(diff: ReactNode): ReactNode
} {
  const active = commenting !== undefined
  const key = commenting?.draftKey
  const read = () => (key === undefined ? null : (drafts.get(key) ?? null))
  const draft = useSyncExternalStore(subscribe, read, read)
  const [dragged, setDragged] = useState<SelectedLineRange | null>(null)
  const [chosen, setChosen] = useState<Chosen | null>(null)
  const [placed, setPlaced] = useState(true)
  const host = useRef<HTMLElement | null>(null)
  const starter = useRef<HTMLButtonElement>(null)
  const byKeyboard = useRef(false)
  // The form is another element when it moves to the top; the caret goes
  // along only if it was in there.
  const focused = useRef(false)

  // A second run of the diff, so only once somebody chooses lines.
  const { parseDiffOptions, expandUnchanged } = options
  const rows = useMemo(() => {
    let made: DiffRow[] | undefined
    return () => {
      made ??= rowsOf(parseDiffFromFile(oldFile, newFile, parseDiffOptions))
      return made
    }
  }, [oldFile, newFile, parseDiffOptions])

  const textOf = (lines: DiffLines) =>
    linesAt(lines.side === 'old' ? oldFile.contents : newFile.contents, lines)

  const side = draft?.side
  const first = draft?.first ?? 0
  const last = draft?.last ?? 0
  const lines = draft?.lines
  const contents = side === 'old' ? oldFile.contents : newFile.contents
  const now = useMemo<'same' | 'changed' | 'gone'>(() => {
    if (lines === undefined) return 'same'
    const text = linesAt(contents, { first, last })
    if (text.length === 0) return 'gone'
    return text.join('\n') === lines.join('\n') ? 'same' : 'changed'
  }, [contents, first, last, lines])

  // The renderer can't mark a line, or let go of one, in a diff without any.
  const empty = draft !== null && !rows().some((row) => row.hunk !== undefined)
  const marks = side !== undefined && now !== 'gone' && !empty
  const lineAnnotations = useMemo(
    () =>
      marks
        ? [
            {
              side:
                side === 'old'
                  ? ('deletions' as const)
                  : ('additions' as const),
              lineNumber: last,
            },
          ]
        : [],
    [marks, side, last],
  )

  const open = (range: SelectedLineRange, keyboard = false) => {
    setDragged(null)
    const picked = linesOfSelection(rows(), range)
    if (key === undefined || picked === null) return
    focused.current = true
    byKeyboard.current = keyboard
    setPlaced(true)
    // Other lines for a form that is open keep what is written in it.
    const comment = draft?.comment ?? ''
    keepDraft(key, { ...picked, lines: textOf(picked), comment })
  }
  const close = () => {
    if (key !== undefined) keepDraft(key, null)
    if (byKeyboard.current) starter.current?.focus()
  }

  // An open form without a word in it is nothing to come back to.
  useEffect(
    () => () => {
      if (key !== undefined && !drafts.get(key)?.comment.trim())
        keepDraft(key, null)
    },
    [key],
  )

  // The renderer draws everything again when an option is another one, so its
  // callbacks stay the same and look up the newest here.
  const latest = useRef({ open, draft })
  latest.current = { open, draft }
  const commentOptions = useMemo<FileDiffOptions<undefined>>(
    () =>
      active
        ? {
            ...options,
            enableGutterUtility: true,
            onGutterUtilityClick: (range) => latest.current.open(range),
            onLineSelectionStart: setDragged,
            onLineSelectionChange: setDragged,
            // The plus has no name, and is no use to the keyboard.
            onLineEnter({ numberElement }) {
              const plus = numberElement.querySelector<HTMLElement>(
                '[data-utility-button]',
              )
              if (!plus) return
              plus.title = 'Comment on this line'
              plus.tabIndex = -1
            },
            onPostRender(container, instance, phase) {
              options.onPostRender?.(container, instance, phase)
              host.current = phase === 'unmount' ? null : container
              const { draft } = latest.current
              const shadow = container.shadowRoot
              if (
                phase === 'unmount' ||
                draft === null ||
                // Nothing is drawn yet.
                !shadow?.querySelector('[data-line]')
              )
                return
              // Its line can be folded away, or gone.
              const on = draft.side === 'old' ? 'deletions' : 'additions'
              setPlaced(
                shadow.querySelector(
                  `slot[name="annotation-${on}-${draft.last}"]`,
                ) !== null,
              )
            },
            unsafeCSS: `${options.unsafeCSS ?? ''}${COMMENT_CSS}`,
          }
        : options,
    [active, options],
  )

  const choice = chosen?.rows === rows ? chosen : null
  const choiceRange = choice && rangeOfRows(rows(), choice)
  useEffect(() => {
    if (!choice) return
    const marked = host.current?.shadowRoot?.querySelectorAll(
      '[data-line][data-selected-line]',
    )
    if (!marked?.length) return
    marked[choice.at < choice.from ? 0 : marked.length - 1].scrollIntoView?.({
      block: 'nearest',
    })
  }, [choice])

  const begin = () => {
    const at = rows().findIndex(
      (row) => row.old === undefined || row.new === undefined,
    )
    if (at >= 0) setChosen({ rows, from: at, at })
  }
  const write = () => {
    if (!choiceRange) return
    setChosen(null)
    open(choiceRange, true)
  }
  const onKeyDown = (event: KeyboardEvent) => {
    if (!choice) return
    const step =
      event.key === 'ArrowDown' ? 1 : event.key === 'ArrowUp' ? -1 : 0
    if (step !== 0) {
      const all = rows()
      let at = choice.at + step
      // Past the lines that are folded away between two changes.
      while (all[at] && all[at].hunk === undefined && !expandUnchanged)
        at += step
      const more = event.shiftKey
      if (all[at] && (!more || at === choice.at + step))
        setChosen({ rows, from: more ? choice.from : at, at })
    } else if (event.key === 'Enter') write()
    else if (event.key === 'Escape') setChosen(null)
    else return
    event.preventDefault()
    event.stopPropagation()
  }

  if (!commenting || key === undefined)
    return { options, diffProps: {}, frame: (diff) => diff }

  const card = draft && (
    <CommentCard
      place={`${newFile.name}, ${lineWords(draft)}`}
      text={draft.comment}
      warning={
        now === 'gone'
          ? 'These lines are gone.'
          : now === 'changed'
            ? 'These lines have changed.'
            : undefined
      }
      focused={focused}
      onText={(comment) => keepDraft(key, { ...draft, comment })}
      onAdd={async () => {
        const comment = draft.comment.trim()
        const changed = now !== 'same'
        if (await commenting.onAdd({ ...draft, comment, changed }))
          keepDraft(key, null)
      }}
      onClose={close}
    />
  )
  const atTop = !marks || !placed

  return {
    options: commentOptions,
    diffKey: empty ? 'empty' : 'diff',
    diffProps: {
      selectedLines:
        dragged ?? choiceRange ?? (marks && draft ? rangeOf(draft) : null),
      lineAnnotations,
      renderAnnotation: () => (atTop ? null : card),
    },
    frame: (diff) => (
      <div
        className="relative flex min-w-0 flex-1 flex-col"
        onPointerCancel={() => setDragged(null)}
      >
        <div className="sticky top-0 z-10" data-keybindings-standdown="">
          <div className="sr-only focus-within:not-sr-only">
            <div className="flex flex-wrap items-center gap-2 border-b border-border bg-panel px-3 py-1.5 font-sans text-xs text-ink-faint">
              <Button
                ref={starter}
                size="sm"
                variant="secondary"
                onClick={choice ? write : begin}
                onKeyDown={onKeyDown}
                onBlur={() => setChosen(null)}
              >
                <MessageSquarePlus aria-hidden />
                Comment on a line
              </Button>
              <p role="status" className="min-w-0 break-words">
                {choice
                  ? `${wordsOf(rows()[choice.at], textOf)}. Arrows move, Shift takes more lines, Enter writes a comment, Escape ends it.`
                  : ''}
              </p>
            </div>
          </div>
        </div>
        {atTop ? card : null}
        {diff}
      </div>
    ),
  }
}

/** The line the keyboard stands on, for a screen reader. */
function wordsOf(row: DiffRow, textOf: (lines: DiffLines) => string[]) {
  const side = row.new === undefined ? 'old' : 'new'
  const line = row[side] ?? 0
  const what =
    row.old === undefined ? 'added' : row.new === undefined ? 'removed' : ''
  const [text = ''] = textOf({ side, first: line, last: line })
  // A line of minified code would be read, and shown, for ever.
  return [`Line ${line}`, what, text.trim().slice(0, 80)]
    .filter(Boolean)
    .join(', ')
}

function CommentCard({
  place,
  text,
  warning,
  focused,
  onText,
  onAdd,
  onClose,
}: {
  place: string
  text: string
  warning?: string
  /** Whether the caret belongs in here. */
  focused: RefObject<boolean>
  onText(text: string): void
  /** While it runs, nothing can be added a second time. */
  onAdd(): Promise<void>
  onClose(): void
}) {
  const field = useRef<HTMLTextAreaElement>(null)
  const [adding, setAdding] = useState(false)
  const blank = text.trim() === ''
  // biome-ignore lint/correctness/useExhaustiveDependencies: other lines were chosen for it, so the caret comes back
  useEffect(() => {
    const at = field.current
    if (!at || !focused.current) return
    at.focus()
    at.setSelectionRange(at.value.length, at.value.length)
  }, [place, focused])
  const add = async () => {
    if (adding || blank) return
    setAdding(true)
    try {
      await onAdd()
    } finally {
      setAdding(false)
    }
  }
  return (
    <div className="mx-3 my-2 flex flex-col gap-1.5 whitespace-normal rounded-lg border border-border bg-panel p-3 font-sans text-body text-ink">
      <p className="break-words text-xs text-ink-faint">{place}</p>
      <Textarea
        ref={field}
        value={text}
        aria-label={`Comment on ${place}`}
        placeholder="Write a comment…"
        dir="auto"
        onFocus={() => {
          focused.current = true
        }}
        onBlur={() => {
          focused.current = false
        }}
        onChange={(event) => onText(event.currentTarget.value)}
        onKeyDown={(event) => {
          // Not the Escape or Enter of an input method.
          if (event.nativeEvent.isComposing) return
          if (event.key === 'Escape') {
            event.preventDefault()
            event.stopPropagation()
            // It would throw the text away: then it only leaves the field.
            if (blank) onClose()
            else event.currentTarget.blur()
          } else if (
            event.key === 'Enter' &&
            (event.metaKey || event.ctrlKey)
          ) {
            event.preventDefault()
            void add()
          }
        }}
      />
      <p role="status" className="text-xs text-warn">
        {warning ? (
          <span className="flex items-center gap-1.5">
            <TriangleAlert aria-hidden className="size-4 shrink-0" />
            {warning}
          </span>
        ) : null}
      </p>
      <div className="flex flex-wrap items-center justify-end gap-1.5">
        <span className="mr-auto text-meta text-ink-ghost">
          <KeyCombo binding="mod+enter" /> to add
        </span>
        <Button size="sm" variant="ghost" onClick={onClose}>
          {blank ? 'Cancel' : 'Discard'}
        </Button>
        <Button size="sm" disabled={adding || blank} onClick={() => void add()}>
          Add to chat
        </Button>
      </div>
    </div>
  )
}
