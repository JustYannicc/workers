import { Button } from '@/components/shadcn/button'
import type { LeftFile, LeftFiles } from '@/lib/backend/take-back'
import { relativeToWorkingDir } from '@/lib/file-search'
import { requestPanelOpen } from '@/lib/panel-context'

/** Why a file stays, behind its name. */
const STAYS: Record<string, string> = {
  changed_since: 'changed again since',
  changed_meanwhile: 'something else changed it too',
  not_kept: 'its earlier content isn’t kept',
  not_seen: 'how the agent left it isn’t known',
  moved_here: 'it can’t go back to where it was',
  not_allowed: 'not allowed',
}

export const whyItStays = (file: LeftFile): string =>
  STAYS[file.reason ?? ''] ?? file.error ?? 'can’t be undone'

export const goes = (file: LeftFile): boolean =>
  file.action === 'restore' || file.action === 'remove'

function Rows({
  title,
  files,
  root,
  says,
}: {
  title: string
  files: LeftFile[]
  root: string | null
  says: (file: LeftFile) => string
}) {
  if (files.length === 0) return null
  return (
    <div className="mt-3">
      <p className="font-medium text-ink">{title}</p>
      <ul className="mt-1">
        {files.map((file) => (
          <li key={file.path} className="break-all">
            {root ? relativeToWorkingDir(root, file.path) : file.path}
            <span className="text-ink-faint">, {says(file)}</span>
          </li>
        ))}
      </ul>
    </div>
  )
}

/** What the part that is left did to files, below the question. `undefined` while it
 * is looked up, `null` when that didn't work. */
export function LeftFilesList({
  left,
  root,
  onLeave,
}: {
  left: LeftFiles | null | undefined
  root: string | null
  /** The person goes to look at the IDE's Timeline instead. */
  onLeave: () => void
}) {
  if (left === undefined) return <p className="mt-3">Looking at the files…</p>
  if (left === null) {
    return (
      <p className="mt-3">
        What came after may have changed files. That couldn’t be looked up, so
        they stay as they are.
      </p>
    )
  }
  const going = left.files.filter(goes)
  const staying = left.files.filter((file) => file.action === 'leave')
  return (
    <>
      <Rows
        title="“Go back with files” also undoes this:"
        files={going}
        root={root}
        says={(file) =>
          file.action === 'remove' ? 'will be deleted' : 'as it was before'
        }
      />
      <Rows
        title={going.length > 0 ? 'These stay:' : 'These files stay changed:'}
        files={staying}
        root={root}
        says={whyItStays}
      />
      {going.some((file) => file.maybe_yours) ? (
        <p className="mt-3">
          If you edited one of these files while the agent worked, that is
          undone too.
        </p>
      ) : null}
      {left.older ? (
        <p className="mt-3">
          Some changes are older than the history goes back. A listed file may
          go back only a part of the way, and what isn’t listed stays.
        </p>
      ) : null}
      {left.beganBefore ? (
        <p className="mt-3">
          The agent was at work already when you sent this message. What it did
          to files in that turn stays.
        </p>
      ) : null}
      {going.length > 0 ? (
        <p className="mt-3">
          You can bring these changes back in{' '}
          {root ? (
            <Button
              variant="link"
              className="h-auto p-0 text-sm text-ink underline underline-offset-3"
              onClick={() => {
                onLeave()
                requestPanelOpen({
                  pageId: 'ide',
                  context: { type: 'timeline', cwd: root },
                })
              }}
            >
              the IDE’s Timeline
            </Button>
          ) : (
            'the IDE’s Timeline'
          )}
          .
        </p>
      ) : null}
    </>
  )
}
