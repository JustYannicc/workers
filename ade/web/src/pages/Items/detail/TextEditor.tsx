import { useState } from 'react'
import { Button } from '@/components/shadcn/button'
import { Textarea } from '@/components/shadcn/textarea'

/** Markdown that was there already, to be changed and saved. */
export function TextEditor({
  value,
  label,
  busy,
  changed = false,
  allowEmpty = false,
  onSave,
  onCancel,
}: {
  value: string
  label: string
  busy: boolean
  /** Somebody else has changed it since it was opened here. */
  changed?: boolean
  allowEmpty?: boolean
  onSave: (text: string) => void
  onCancel: () => void
}) {
  const [text, setText] = useState(value)
  const ready = !busy && text !== value && (allowEmpty || !!text.trim())
  return (
    <form
      className="min-w-0 space-y-2"
      onSubmit={(event) => {
        event.preventDefault()
        if (ready) onSave(text)
      }}
    >
      <Textarea
        autoFocus
        dir="auto"
        aria-label={label}
        className="max-h-96 min-h-24"
        disabled={busy}
        value={text}
        onChange={(event) => setText(event.target.value)}
        onKeyDown={(event) => {
          if (event.key !== 'Escape' || text !== value) return
          event.stopPropagation()
          onCancel()
        }}
      />
      {changed ? (
        <p role="status" className="text-xs text-warn-strong">
          Somebody has changed this text since you opened it. Saving replaces
          theirs.
        </p>
      ) : null}
      <div className="flex justify-end gap-2">
        <Button size="sm" variant="ghost" disabled={busy} onClick={onCancel}>
          Cancel
        </Button>
        <Button type="submit" size="sm" disabled={!ready}>
          {busy ? 'Saving…' : 'Save'}
        </Button>
      </div>
    </form>
  )
}
