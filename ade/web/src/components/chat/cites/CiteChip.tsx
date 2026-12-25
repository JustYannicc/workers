// Copyright (c) 2026 T3 Tools Inc. (MIT, see ade/NOTICE)
// From apps/web/src/components/chat/AssistantCitationChip.tsx. The chip has
// the look of iii's attachments.

import { MessageSquareQuote, Pencil, X } from '@iii-workers/icons'
import {
  type ComponentProps,
  useContext,
  useEffect,
  useRef,
  useState,
} from 'react'
import {
  Popover,
  PopoverContent,
  PopoverTrigger,
} from '@/components/shadcn/popover'
import { Pressable } from '@/components/ui/Pressable'
import {
  type Cite,
  citeAttachment,
  isKnownSource,
  MAX_COMMENT_CHARS,
  withComment,
} from '@/lib/cites/cite'
import type { CiteAnchor } from '@/lib/cites/selection'
import { cn } from '@/lib/utils'
import type { Attachment } from '@/types/chat'
import {
  CommentEditor,
  type CommentEditorHandle,
  commentChanged,
} from './CommentEditor'
import {
  CiteDraftContext,
  CiteOpenContext,
  endStart,
  startedAnchor,
} from './context'
import { markWhileCommenting } from './source-highlight'

const flat = (text: string) => text.replace(/\s+/g, ' ').trim()

/** What the chip reads: the comment, or else the first words of the quote. */
export function citeLabel(cite: Cite): string {
  return flat(cite.comment ?? '') || flat(cite.text)
}

// Measure Save before placing it under the click.
function saveOffset(popup: HTMLElement | null) {
  const save = popup?.querySelector('[data-cite-save]')
  if (!popup || !save) return null
  const button = save.getBoundingClientRect()
  const bounds = popup.getBoundingClientRect()
  return {
    x: bounds.right - button.left - button.width / 2,
    y: bounds.bottom - button.top - button.height / 2,
  }
}

/** Where the comment box attaches; its in-view check must use the same rect. */
function anchorRect({ source, range, clickedAt }: CiteAnchor) {
  const bounds = source.getBoundingClientRect()
  if (clickedAt) {
    return new DOMRect(
      bounds.left + clickedAt.x,
      bounds.top + clickedAt.y,
      0,
      0,
    )
  }
  const rects = range.getClientRects()
  const rect = rects[rects.length - 1] ?? range.getBoundingClientRect()
  // Code blocks and tables scroll sideways inside the message, so the quote
  // can end in their hidden overflow. The box only shifts while it still
  // touches its anchor, so clamp that to the message's width.
  const left = Math.min(Math.max(rect.left, bounds.left), bounds.right)
  const right = Math.max(Math.min(rect.right, bounds.right), left)
  return new DOMRect(left, rect.top, right - left, rect.height)
}

/**
 * Comments that are being written, by chip. The composer is drawn anew when
 * another chat was open, and the half-written comment has to outlive that.
 */
const halfWritten = new Map<string, { comment: string; isNew: boolean }>()

function CommentButton(props: ComponentProps<typeof Pressable>) {
  return (
    <Pressable
      {...props}
      className="flex h-8 w-7 shrink-0 items-center justify-center text-ink-faint transition-colors hover:text-ink focus-visible:ring-2 focus-visible:ring-inset"
    />
  )
}

/** The rest of what a quote that isn't from the chat takes along. */
function sourceText({ source }: Cite): string {
  if (!isKnownSource(source)) return JSON.stringify(source)
  switch (source.kind) {
    case 'page':
      return source.url
    case 'code':
      return `${source.path}, lines ${source.from_line} to ${source.to_line}`
    case 'diff':
      return source.path
    case 'terminal':
      return `${source.name}, lines ${source.from_line} to ${source.to_line}`
    case 'reply':
      return ''
  }
}

/** All of it, before it goes: the agent gets the text around a diff too. */
function WholeQuote({ cite }: { cite: Cite }) {
  const { source } = cite
  const around =
    isKnownSource(source) && source.kind === 'diff' ? source.diff : ''
  return (
    <div className="flex max-h-[50dvh] flex-col gap-2 overflow-y-auto text-sm">
      {/* Not a link: a quote can come from anywhere. */}
      <p className="text-ink-faint wrap-anywhere">{sourceText(cite)}</p>
      <div
        dir="auto"
        data-cite-text=""
        className="whitespace-pre-wrap wrap-anywhere"
      >
        {cite.text}
      </div>
      {around !== '' && around !== cite.text ? (
        <pre className="border-t border-edge pt-2 font-mono text-xs whitespace-pre-wrap wrap-anywhere">
          {around}
        </pre>
      ) : null}
    </div>
  )
}

/** The quote's own part of the chip. */
function FaceButton({
  label,
  ...props
}: ComponentProps<typeof Pressable> & { label: string }) {
  return (
    <Pressable
      {...props}
      className="flex h-full min-w-0 items-center rounded-none text-left hover:bg-surface-hover focus-visible:ring-2 focus-visible:ring-inset"
    >
      <span className="flex size-8 shrink-0 items-center justify-center border-r border-edge">
        <MessageSquareQuote size={16} aria-hidden className="text-ink-faint" />
      </span>
      <span className="min-w-0 max-w-[16em] truncate px-2.5" dir="auto">
        {label}
      </span>
    </Pressable>
  )
}

/** A cite in the composer, with its comment. */
export function CiteChip({
  attachment,
  cite,
  onRemove,
  className,
}: {
  attachment: Attachment
  cite: Cite
  onRemove?: (id: string) => void
  className?: string
}) {
  const openSource = useContext(CiteOpenContext)
  const draft = useContext(CiteDraftContext)
  // Just taken from the transcript: its comment is asked for at once, there.
  const [fresh, setFresh] = useState(() => startedAnchor(cite))
  const [resumed, setResumed] = useState(
    () => halfWritten.get(attachment.id) ?? null,
  )
  const [open, setOpen] = useState(fresh !== null || resumed !== null)
  const [gone, setGone] = useState(false)
  const inputRef = useRef<HTMLTextAreaElement>(null)
  const popupRef = useRef<HTMLDivElement>(null)
  const editorRef = useRef<CommentEditorHandle>(null)
  const written = useRef<string | null>(resumed?.comment ?? null)
  const anchor = gone ? null : fresh

  useEffect(() => {
    if (fresh) endStart(fresh)
  }, [fresh])

  useEffect(() => {
    if (!open || !fresh || gone) return
    const stop = markWhileCommenting(fresh, cite, () => setGone(true))
    // The box would hide with an anchor that scrolls away, and the caret in it.
    const { viewport } = fresh
    const checkInView = () => {
      const rect = anchorRect(fresh)
      const bounds = viewport.getBoundingClientRect()
      if (rect.bottom <= bounds.top || rect.top >= bounds.bottom) setGone(true)
    }
    viewport.addEventListener('scroll', checkInView, {
      capture: true,
      passive: true,
    })
    return () => {
      viewport.removeEventListener('scroll', checkInView, { capture: true })
      stop()
    }
  }, [open, fresh, gone, cite])

  const isNew = fresh !== null || resumed?.isNew === true
  const close = (focus = true) => {
    written.current = null
    halfWritten.delete(attachment.id)
    setOpen(false)
    setFresh(null)
    setResumed(null)
    if (focus) draft?.focus()
  }
  const save = (comment: string, focus = true) => {
    if (commentChanged(comment, cite.comment)) {
      draft?.change(attachment.id, citeAttachment(withComment(cite, comment)))
    }
    close(focus)
  }
  const label = citeLabel(cite)

  return (
    <span
      data-attachment-chip="composer"
      data-cite-chip=""
      className={cn(
        'inline-flex h-8 max-w-[28rem] items-center overflow-hidden rounded-md bg-surface font-inter text-sm text-ink ring-1 ring-inset ring-edge',
        className,
      )}
    >
      {cite.source.kind === 'reply' ? (
        <FaceButton
          label={label}
          onClick={() => openSource?.(cite)}
          disabled={!openSource}
          aria-label={`${attachment.name}: ${label}. Show where it is from`}
          title={cite.text.slice(0, 600)}
        />
      ) : (
        // Nowhere in this chat to go to: what goes along is read here.
        <Popover>
          <PopoverTrigger
            aria-label={`${attachment.name}: ${label}. Show all of it`}
            render={<FaceButton label={label} />}
          />
          <PopoverContent
            aria-label="The whole quote"
            className="w-120 max-w-[calc(100vw-1rem)]"
            side="top"
            align="start"
            onPointerDown={(event) => event.stopPropagation()}
          >
            <WholeQuote cite={cite} />
          </PopoverContent>
        </Popover>
      )}
      {draft ? (
        <Popover
          open={open}
          onOpenChange={(next, details) => {
            if (next) {
              setOpen(true)
              return
            }
            if (details.reason === 'escape-key') {
              if (editorRef.current?.confirmDiscard()) details.cancel()
              else close()
              return
            }
            // A press elsewhere keeps what was written.
            const comment = written.current
            if (comment !== null && comment.length > MAX_COMMENT_CHARS) {
              details.cancel()
              return
            }
            // It also takes the focus to where it was.
            save(
              comment ?? cite.comment ?? '',
              details.reason === 'trigger-press',
            )
          }}
        >
          <PopoverTrigger
            aria-label={
              cite.comment ? 'Edit the comment' : 'Comment on the quote'
            }
            data-cite-comment=""
            render={<CommentButton />}
          >
            <Pencil size={16} aria-hidden />
          </PopoverTrigger>
          {open ? (
            <PopoverContent
              ref={popupRef}
              aria-label="Comment on the quote"
              className="w-80 max-w-[calc(100vw-1rem)]"
              side={anchor && !anchor.clickedAt ? 'bottom' : 'top'}
              align="end"
              alignOffset={
                anchor?.clickedAt
                  ? () => -(saveOffset(popupRef.current)?.x ?? 0)
                  : undefined
              }
              sideOffset={
                anchor?.clickedAt
                  ? ({ side, positioner }) => {
                      const offset = saveOffset(popupRef.current)
                      if (!offset || side !== 'top') return 4
                      // If the box would shift sideways, keep its whole row
                      // of buttons clear of the pointer.
                      const right = anchorRect(anchor).right + offset.x
                      return right > window.innerWidth - 8 ||
                        right - positioner.width < 8
                        ? 4
                        : -offset.y
                    }
                  : undefined
              }
              anchor={
                anchor
                  ? {
                      contextElement: anchor.source,
                      getBoundingClientRect: () => anchorRect(anchor),
                    }
                  : undefined
              }
              initialFocus={() => {
                const input = inputRef.current
                if (input) {
                  input.focus({ preventScroll: true })
                  input.setSelectionRange(
                    input.value.length,
                    input.value.length,
                  )
                  input.scrollTop = input.scrollHeight
                }
                return false
              }}
              finalFocus={() => false}
              onPointerDown={(event) => event.stopPropagation()}
            >
              <CommentEditor
                saved={cite.comment}
                written={resumed?.comment ?? null}
                inputRef={inputRef}
                editorRef={editorRef}
                onDraftChange={(comment) => {
                  written.current = comment
                  halfWritten.set(attachment.id, { comment, isNew })
                }}
                onSave={save}
                onSaveAndSend={(comment) => {
                  save(comment)
                  draft.send()
                }}
                onCancel={() => {
                  if (isNew) draft.remove(attachment.id)
                  close()
                }}
              />
            </PopoverContent>
          ) : null}
        </Popover>
      ) : null}
      {onRemove ? (
        <Pressable
          onClick={() => {
            halfWritten.delete(attachment.id)
            onRemove(attachment.id)
          }}
          className="flex h-8 w-7 shrink-0 items-center justify-center text-ink-faint transition-colors hover:text-ink focus-visible:ring-2 focus-visible:ring-inset"
          aria-label={`remove ${attachment.name}`}
        >
          <X size={16} aria-hidden />
        </Pressable>
      ) : null}
    </span>
  )
}
