import { lazy, Suspense } from 'react'
import type { Attachment } from '@/types/chat'

const load = () => import('./DrawDialog')
const DrawDialog = lazy(load)

/**
 * Opens the drawing tools for a picture of the draft. They come first: a part
 * that can't be loaded would take the page down. The browser remembers the
 * failure, so only a reload tries it again.
 */
export function openDrawing(
  open: () => void,
  say: (notice: string) => void,
): void {
  load().then(open, () =>
    say('The drawing tools could not be loaded. Reload the page.'),
  )
}

/** The dialog over either message box, for the picture `drawn`. */
export function DrawOnDraft({
  drawn,
  onDone,
}: {
  drawn: Attachment | undefined
  onDone: (result: Attachment | null, failure?: string) => void
}) {
  if (!drawn?.file) return null
  return (
    <Suspense fallback={null}>
      <DrawDialog
        key={drawn.id}
        attachment={{ ...drawn, file: drawn.file }}
        onDone={onDone}
      />
    </Suspense>
  )
}
