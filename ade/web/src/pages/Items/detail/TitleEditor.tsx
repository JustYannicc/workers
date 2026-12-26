// From T3 Code (MIT), see ade/NOTICE.
import { Button } from '@/components/shadcn/button'
import { Input } from '@/components/shadcn/input'
import { findAction } from './allowed-actions'
import { EditButton } from './EditButton'
import { TITLE, useEdit } from './edits'
import { useItemActions } from './item-actions'

/** The title, which can be changed in its place where the service allows it. */
export function TitleEditor() {
  const { answer, busy, drafts, run } = useItemActions()
  const { title } = answer.item
  const { edit: typed, ...typing } = useEdit(drafts, TITLE)
  const edit = findAction(answer.can, 'edit')
  const offered = edit?.needs?.some(({ field }) => field === 'title')

  if (!typed || !edit)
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
          onClick={() => typing.begin(title)}
        />
      </div>
    )

  const next = typed.text.trim()
  const save = () => {
    if (next === title) typing.cancel()
    else void run(edit, { title: next }, undefined, () => typing.saved(next))
  }
  return (
    <form
      className="flex flex-wrap items-center justify-end gap-2"
      onSubmit={(event) => {
        event.preventDefault()
        if (!busy && next) save()
      }}
    >
      <Input
        autoFocus={typed.text === typed.from}
        dir="auto"
        aria-label="Title"
        className="min-w-48 flex-1"
        disabled={!!busy}
        value={typed.text}
        onChange={(event) => typing.write(event.target.value)}
        onKeyDown={(event) => {
          if (event.key !== 'Escape') return
          event.stopPropagation()
          // What was written stays; "Cancel" throws it away.
          if (typed.text === typed.from) typing.cancel()
          else event.currentTarget.blur()
        }}
      />
      {title !== typed.from && title !== next ? (
        <p
          role="status"
          className="w-full text-xs text-warn-strong wrap-anywhere"
        >
          The title is “{title}” by now. Saving replaces it.
        </p>
      ) : null}
      <Button
        size="sm"
        variant="ghost"
        disabled={!!busy}
        onClick={typing.cancel}
      >
        Cancel
      </Button>
      <Button type="submit" size="sm" disabled={!!busy || !next}>
        {busy ? 'Saving…' : 'Save'}
      </Button>
    </form>
  )
}
