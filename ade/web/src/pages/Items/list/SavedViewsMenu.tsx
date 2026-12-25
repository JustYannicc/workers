// From T3 Code (MIT), see ade/NOTICE.
import { Bookmark, Check, Plus } from '@iii-workers/icons'
import { useId, useState } from 'react'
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
import { Label } from '@/components/shadcn/label'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from '@/components/ui/DropdownMenu'
import type { ItemKind } from '../types'
import { readSavedViews, type SavedView, writeSavedViews } from './kept'
import { sameView, type View } from './view'

const LONGEST = 80

function nameError(name: string, views: readonly SavedView[], id?: string) {
  const wanted = name.trim().toLowerCase()
  if (!wanted) return 'Give this view a name.'
  return views.some(
    (view) => view.id !== id && view.name.toLowerCase() === wanted,
  )
    ? 'A view with this name is there already.'
    : null
}

/** Search, filters and order under a name. */
export function SavedViewsMenu({
  kind,
  view,
  onApply,
}: {
  kind: ItemKind
  view: View
  onApply: (view: View) => void
}) {
  const [views, setViews] = useState(() => readSavedViews(kind))
  const [pickedId, setPickedId] = useState<string | null>(null)
  const [editor, setEditor] = useState<{ id?: string; name: string } | null>(
    null,
  )
  const [failed, setFailed] = useState(false)
  const inputId = useId()
  const errorId = useId()

  // The one that was picked stays picked while somebody changes it.
  const picked =
    views.find(({ id }) => id === pickedId) ??
    views.find((saved) => sameView(saved.view, view))
  const changed = picked !== undefined && !sameView(picked.view, view)
  const error = editor ? nameError(editor.name, views, editor.id) : null

  const keep = (next: SavedView[]) => {
    const kept = writeSavedViews(kind, next)
    setFailed(!kept)
    if (kept) setViews(next)
    return kept
  }
  const saveName = () => {
    if (!editor || error) return
    const name = editor.name.trim()
    const id = editor.id ?? crypto.randomUUID()
    const next = editor.id
      ? views.map((saved) => (saved.id === id ? { ...saved, name } : saved))
      : [...views, { id, name, view }]
    if (!keep(next)) return
    setPickedId(id)
    setEditor(null)
  }

  return (
    <>
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <Button
            variant="secondary"
            aria-label={
              picked
                ? `Saved views: ${picked.name}${changed ? ', changed' : ''}`
                : 'Saved views'
            }
          >
            <Bookmark aria-hidden />
            <span dir="auto" className="max-w-32 truncate">
              {picked?.name ?? 'Views'}
            </span>
            {changed ? <span title="Changed since it was saved">*</span> : null}
          </Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end" className="max-w-72">
          {views.map((saved) => (
            <DropdownMenuItem
              key={saved.id}
              onClick={() => {
                setPickedId(saved.id)
                onApply(saved.view)
              }}
            >
              {saved.id === picked?.id && !changed ? (
                <Check aria-hidden />
              ) : (
                <Bookmark aria-hidden />
              )}
              <span dir="auto" className="truncate">
                {saved.name}
              </span>
            </DropdownMenuItem>
          ))}
          {views.length > 0 ? <DropdownMenuSeparator /> : null}
          <DropdownMenuItem onClick={() => setEditor({ name: '' })}>
            <Plus aria-hidden />
            Save this view…
          </DropdownMenuItem>
          {picked ? (
            <>
              {changed ? (
                <DropdownMenuItem
                  onClick={() =>
                    keep(
                      views.map((saved) =>
                        saved.id === picked.id ? { ...saved, view } : saved,
                      ),
                    )
                  }
                >
                  Update “{picked.name}”
                </DropdownMenuItem>
              ) : null}
              <DropdownMenuItem
                onClick={() => setEditor({ id: picked.id, name: picked.name })}
              >
                Rename…
              </DropdownMenuItem>
              <DropdownMenuItem
                variant="destructive"
                onClick={() => keep(views.filter(({ id }) => id !== picked.id))}
              >
                Delete “{picked.name}”
              </DropdownMenuItem>
            </>
          ) : null}
          {failed ? (
            <p role="alert" className="px-2 py-1 text-xs text-alert">
              This browser did not save it.
            </p>
          ) : null}
        </DropdownMenuContent>
      </DropdownMenu>
      <Dialog
        open={editor !== null}
        onOpenChange={(open) => {
          if (!open) setEditor(null)
        }}
      >
        <DialogContent>
          <form
            className="flex flex-col gap-4"
            onSubmit={(event) => {
              event.preventDefault()
              saveName()
            }}
          >
            <DialogHeader>
              <DialogTitle>
                {editor?.id ? 'Rename view' : 'Save view'}
              </DialogTitle>
              <DialogDescription>
                Keeps the search, the filters and the order, in this browser.
              </DialogDescription>
            </DialogHeader>
            <div className="flex flex-col gap-2">
              <Label htmlFor={inputId}>Name</Label>
              <Input
                id={inputId}
                autoFocus
                value={editor?.name ?? ''}
                maxLength={LONGEST}
                placeholder="For example: waits for me"
                aria-invalid={Boolean(editor?.name && error)}
                aria-describedby={errorId}
                onChange={(event) =>
                  setEditor({ ...editor, name: event.target.value })
                }
              />
              <p id={errorId} role="alert" className="text-xs text-alert">
                {failed
                  ? 'This browser did not save it.'
                  : editor?.name
                    ? error
                    : null}
              </p>
            </div>
            <DialogFooter>
              <Button
                type="button"
                variant="secondary"
                onClick={() => setEditor(null)}
              >
                Cancel
              </Button>
              <Button type="submit" disabled={error !== null}>
                Save
              </Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>
    </>
  )
}
