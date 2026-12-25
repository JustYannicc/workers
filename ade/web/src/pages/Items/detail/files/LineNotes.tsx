// From T3 Code (MIT), see ade/NOTICE.
import { MessageSquare, Trash2, TriangleAlert } from '@iii-workers/icons'
import { Button } from '@/components/shadcn/button'
import { IconButton } from '@/components/ui/IconButton'
import { CommentForm } from './CommentForm'
import { type CodeItem, useCode } from './code-context'
import { lineWords } from './lines'
import { OpenThere } from './OpenThere'
import {
  changeDrafts,
  type DraftComment,
  dropComments,
  keepComment,
  useDrafts,
} from './review-drafts'
import { CARD, ThreadCard } from './ThreadCard'
import type { Notes } from './threads'

/** Everything under one line of the diff. */
export function LineNotes({ notes, item }: { notes: Notes; item: CodeItem }) {
  return (
    <div className="font-inter">
      {notes.why ? <NoPatch why={notes.why} item={item} /> : null}
      {notes.threads.map((thread) => (
        <ThreadCard key={thread.id} thread={thread} />
      ))}
      {notes.drafts.map((draft) => (
        <DraftCard key={draft.id} draft={draft} />
      ))}
      {notes.writing ? <Writing /> : null}
    </div>
  )
}

function NoPatch({ why, item }: { why: string; item: CodeItem }) {
  const { load } = useCode()
  return (
    <div className="flex flex-wrap items-center gap-x-3 gap-y-1 px-3 py-2 text-xs text-ink-faint">
      <span className="min-w-0 break-words">{why}</span>
      {item.file.no_patch === 'too_big' ? (
        <Button
          size="xs"
          variant="secondary"
          disabled={item.loading}
          onClick={() => load(item.id)}
        >
          {item.loading ? 'Reading…' : 'Read it'}
        </Button>
      ) : null}
      <OpenThere file={item.file} />
    </div>
  )
}

/** Said wherever a comment was written on an earlier commit. */
function MayHaveChanged() {
  return (
    <p className="mt-1 flex items-center gap-1.5 text-xs text-warn">
      <TriangleAlert aria-hidden className="size-4 shrink-0" />
      Written before the last push. These lines may have changed.
    </p>
  )
}

export function DraftCard({
  draft: { id, on, body },
  showPlace = false,
}: {
  draft: DraftComment
  showPlace?: boolean
}) {
  const { drafts, head } = useCode()
  return (
    <div className={`${CARD} border-dashed`}>
      <div className="flex items-center gap-2 text-xs text-ink-faint">
        <MessageSquare aria-hidden className="size-4 shrink-0" />
        <span className="min-w-0 truncate">
          {showPlace ? `${on.path}, ${lineWords(on)}` : 'Not sent yet'}
        </span>
        <IconButton
          size="xs"
          label="Discard this comment"
          className="ml-auto"
          onClick={() => dropComments(drafts, [id])}
        >
          <Trash2 />
        </IconButton>
      </div>
      <p dir="auto" className="mt-1 whitespace-pre-wrap break-words">
        {body}
      </p>
      {on.head_sha === head ? null : <MayHaveChanged />}
    </div>
  )
}

/** The comment being written, on its line or, without one, in the review. */
export function Writing() {
  const { drafts, head } = useCode()
  const { writing } = useDrafts(drafts)
  if (!writing) return null
  const place = `${writing.on.path}, ${lineWords(writing.on)}`
  return (
    <div className={CARD}>
      <p className="mb-1.5 truncate text-xs text-ink-faint">{place}</p>
      <CommentForm
        label={`Comment on ${place}`}
        submit="Add to review"
        text={writing.body}
        onText={(body) =>
          changeDrafts(drafts, (now) =>
            now.writing ? { ...now, writing: { ...now.writing, body } } : now,
          )
        }
        onSubmit={() => keepComment(drafts)}
        onCancel={() => changeDrafts(drafts, ({ writing: _, ...rest }) => rest)}
      />
      {writing.on.head_sha === head ? null : <MayHaveChanged />}
    </div>
  )
}
