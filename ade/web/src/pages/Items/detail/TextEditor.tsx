import { useState } from 'react'
import { Button } from '@/components/shadcn/button'
import { Textarea } from '@/components/shadcn/textarea'

/** Markdown that was there already, to be changed and saved. */
export function TextEditor({
  value,
  label,
  busy,
  now,
  allowEmpty = false,
  onSave,
  onCancel,
}: {
  value: string
  label: string
  busy: boolean
  /** What it says by now, also when somebody else has changed it. */
  now: string
  allowEmpty?: boolean
  onSave: (text: string) => void
  onCancel: () => void
}) {
  const [text, setText] = useState(value)
  const isChanged = now !== value && now !== text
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
      {isChanged ? (
        <div className="space-y-1 text-xs">
          <p role="status" className="text-warn-strong">
            Somebody has changed this text since you opened it. Saving replaces
            theirs.
          </p>
          <details>
            <summary className="cursor-pointer text-ink-faint hover:text-ink">
              Show theirs
            </summary>
            <p
              dir="auto"
              className="mt-1 max-h-60 overflow-y-auto rounded-md border border-border p-2 whitespace-pre-wrap wrap-anywhere"
            >
              {now || 'It is empty now.'}
            </p>
          </details>
        </div>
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
