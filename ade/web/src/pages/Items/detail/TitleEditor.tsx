// From T3 Code (MIT), see ade/NOTICE.
import { useState } from 'react'
import { Button } from '@/components/shadcn/button'
import { Input } from '@/components/shadcn/input'
import { findAction } from './allowed-actions'
import { EditButton } from './EditButton'
import { useItemActions } from './item-actions'

/** The title, which can be changed in its place where the service allows it. */
export function TitleEditor() {
  const { answer, busy, run } = useItemActions()
  const { title } = answer.item
  const [draft, setDraft] = useState<string | null>(null)
  const edit = findAction(answer.can, 'edit')
  const offered = edit?.needs?.some(({ field }) => field === 'title')

  if (draft === null || !edit)
    return (
      <div className="group flex min-h-6 min-w-0 items-start gap-1">
        <h2
          dir="auto"
          className="min-w-0 flex-1 text-base leading-snug font-semibold wrap-anywhere"
        >
          {title}
        </h2>
        <EditButton
          action={offered ? edit : undefined}
          label="Edit the title"
          onClick={() => setDraft(title)}
        />
      </div>
    )

  const next = draft.trim()
  const save = async () => {
    if (next && next !== title) {
      const { became } = await run(edit, { title: next })
      if (became !== 'done') return
    }
    setDraft(null)
  }
  return (
    <form
      className="flex flex-wrap items-center justify-end gap-2"
      onSubmit={(event) => {
        event.preventDefault()
        if (!busy) void save()
      }}
    >
      <Input
        autoFocus
        dir="auto"
        aria-label="Title"
        className="min-w-48 flex-1"
        disabled={!!busy}
        value={draft}
        onChange={(event) => setDraft(event.target.value)}
        onKeyDown={(event) => {
          if (event.key !== 'Escape') return
          event.stopPropagation()
          // What was written stays; "Cancel" throws it away.
          if (draft === answer.item.title) setDraft(null)
          else event.currentTarget.blur()
        }}
      />
      <Button
        size="sm"
        variant="ghost"
        disabled={!!busy}
        onClick={() => setDraft(null)}
      >
        Cancel
      </Button>
      <Button type="submit" size="sm" disabled={!!busy || !next}>
        {busy ? 'Saving…' : 'Save'}
      </Button>
    </form>
  )
}
