// From T3 Code (MIT), see ade/NOTICE.
import { useState } from 'react'
import { Button } from '@/components/shadcn/button'
import { Textarea } from '@/components/shadcn/textarea'
import { KeyCombo } from '@/components/ui/KeyCombo'

/** Where a comment or an answer is written. What is in it is kept outside. */
export function CommentForm({
  text,
  onText,
  label,
  submit,
  onSubmit,
  onCancel,
}: {
  text: string
  onText: (text: string) => void
  label: string
  /** The word on the button. */
  submit: string
  /** While a promise runs, nothing can be sent a second time. */
  onSubmit: () => void | Promise<void>
  onCancel: () => void
}) {
  const [sending, setSending] = useState(false)
  const send = async () => {
    if (sending || !text.trim()) return
    setSending(true)
    try {
      await onSubmit()
    } finally {
      setSending(false)
    }
  }
  return (
    <div className="flex flex-col gap-1.5">
      <Textarea
        autoFocus
        value={text}
        aria-label={label}
        placeholder="Write a comment…"
        dir="auto"
        onChange={(event) => onText(event.currentTarget.value)}
        onKeyDown={(event) => {
          // Not the Escape or Enter of an input method.
          if (event.nativeEvent.isComposing) return
          if (event.key === 'Escape') {
            event.preventDefault()
            event.stopPropagation()
            onCancel()
          } else if (
            event.key === 'Enter' &&
            (event.metaKey || event.ctrlKey)
          ) {
            event.preventDefault()
            void send()
          }
        }}
      />
      <div className="flex flex-wrap items-center justify-end gap-1.5">
        <span className="mr-auto text-meta text-ink-ghost">
          <KeyCombo binding="mod+enter" /> to send
        </span>
        <Button size="xs" variant="ghost" onClick={onCancel}>
          Cancel
        </Button>
        <Button
          size="xs"
          disabled={sending || !text.trim()}
          onClick={() => void send()}
        >
          {sending ? 'Sending…' : submit}
        </Button>
      </div>
    </div>
  )
}
