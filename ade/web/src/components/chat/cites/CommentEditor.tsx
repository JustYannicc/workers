// Copyright (c) 2026 T3 Tools Inc. (MIT, see ade/NOTICE)
// From apps/web/src/components/chat/AssistantCitationCommentEditor.tsx,
// without its dictation.

import {
  type Ref,
  type RefObject,
  useImperativeHandle,
  useRef,
  useState,
} from 'react'
import { flushSync } from 'react-dom'
import { Button } from '@/components/shadcn/button'
import { MAX_COMMENT_CHARS } from '@/lib/cites/cite'
import { shortcutPlatform } from '@/lib/keybindings/bindings'

export interface CommentEditorHandle {
  /** True when there is something to lose, after asking whether to. */
  confirmDiscard: () => boolean
}

/** Whether a draft differs from what is saved; outer whitespace doesn't count. */
export function commentChanged(draft: string, saved: string | undefined) {
  return draft.trim() !== (saved ?? '').trim()
}

export function CommentEditor({
  saved,
  written,
  inputRef,
  editorRef,
  onDraftChange,
  onSave,
  onSaveAndSend,
  onCancel,
}: {
  saved: string | undefined
  /** What was written before the box was drawn anew, not saved yet. */
  written: string | null
  inputRef: RefObject<HTMLTextAreaElement | null>
  editorRef: Ref<CommentEditorHandle>
  onDraftChange: (comment: string) => void
  onSave: (comment: string) => void
  onSaveAndSend: (comment: string) => void
  onCancel: () => void
}) {
  const [comment, setComment] = useState(written ?? saved ?? '')
  const [confirming, setConfirming] = useState(false)
  const keepEditingRef = useRef<HTMLButtonElement>(null)
  const tooLong = comment.length > MAX_COMMENT_CHARS
  const sendShortcut = shortcutPlatform() === 'mac' ? '⌘↵' : 'Ctrl+↵'

  const confirmDiscard = () => {
    if (!commentChanged(comment, saved)) return false
    flushSync(() => setConfirming(true))
    keepEditingRef.current?.focus()
    return true
  }
  const cancel = () => {
    if (!confirmDiscard()) onCancel()
  }
  // The field keeps its caret while blurred, so focus resumes exactly there.
  const keepEditing = () => {
    flushSync(() => setConfirming(false))
    inputRef.current?.focus()
  }
  useImperativeHandle(editorRef, () => ({ confirmDiscard }))

  return (
    // biome-ignore lint/a11y/noStaticElementInteractions: keys of the field and its buttons, kept from the composer around them
    <div
      data-cite-comment-editor=""
      onKeyDown={(event) => {
        event.stopPropagation()
        if (event.nativeEvent.isComposing || event.keyCode === 229) return
        if (event.key !== 'Escape') return
        event.preventDefault()
        if (confirming) keepEditing()
        else cancel()
      }}
    >
      <textarea
        ref={inputRef}
        aria-label="Comment on the marked text"
        aria-description="Enter saves the comment, Command or Ctrl+Enter saves it and sends the message, Shift+Enter makes a new line."
        aria-invalid={tooLong || undefined}
        placeholder="Add a comment, or leave it empty"
        rows={2}
        className="field-sizing-content block max-h-40 min-h-16 w-full resize-none bg-transparent px-1 py-1.5 text-base outline-none placeholder:text-ink-ghost pointer-fine:text-sm"
        value={comment}
        onChange={(event) => {
          setConfirming(false)
          setComment(event.currentTarget.value)
          onDraftChange(event.currentTarget.value)
        }}
        onPointerDown={() => flushSync(() => setConfirming(false))}
        onKeyDown={(event) => {
          if (
            event.key !== 'Enter' ||
            event.shiftKey ||
            event.altKey ||
            event.nativeEvent.isComposing ||
            event.keyCode === 229
          ) {
            return
          }
          event.preventDefault()
          if (tooLong) return
          if (event.metaKey || event.ctrlKey) onSaveAndSend(comment)
          else onSave(comment)
        }}
      />
      {tooLong ? (
        <p role="status" className="pt-1 text-xs text-destructive-ink">
          A comment can have up to {MAX_COMMENT_CHARS.toLocaleString('en-US')}{' '}
          characters.
        </p>
      ) : null}
      <div className="mt-2 flex flex-wrap items-center justify-end gap-1.5">
        {confirming ? (
          <>
            <p role="status" className="me-auto text-xs text-ink-faint">
              Discard your comment?
            </p>
            <Button variant="destructive" size="xs" onClick={onCancel}>
              Discard
            </Button>
            <Button ref={keepEditingRef} size="xs" onClick={keepEditing}>
              Keep editing
            </Button>
          </>
        ) : (
          <>
            <Button
              variant="quiet"
              size="xs"
              // Escape cancels; Tab from the comment goes to Save, so that
              // Enter can't discard a new cite.
              tabIndex={-1}
              onPointerDown={(event) => event.preventDefault()}
              onClick={cancel}
            >
              Cancel
            </Button>
            <Button
              size="xs"
              disabled={tooLong}
              data-cite-save=""
              onPointerDown={(event) => event.preventDefault()}
              onClick={() => onSave(comment)}
            >
              {tooLong ? 'Shorten the comment' : 'Save'}
              {tooLong ? null : (
                <span aria-hidden className="opacity-70 pointer-coarse:hidden">
                  ↵
                </span>
              )}
            </Button>
            {tooLong ? null : (
              <Button
                variant="outline"
                size="xs"
                onPointerDown={(event) => event.preventDefault()}
                onClick={() => onSaveAndSend(comment)}
              >
                Send
                <span
                  aria-hidden
                  className="text-ink-faint pointer-coarse:hidden"
                >
                  {sendShortcut}
                </span>
              </Button>
            )}
          </>
        )}
      </div>
    </div>
  )
}
