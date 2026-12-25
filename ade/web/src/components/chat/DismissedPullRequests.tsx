import { ChevronDown, Eye, GitPullRequest } from '@iii-workers/icons'
import { useState } from 'react'
import { Row } from './context-panel-parts'
import { RowAction } from './ServersSection'

/** The pull requests taken off this chat's list, each with its way back. */
export function DismissedPullRequests({
  dismissed,
  onRestore,
}: {
  dismissed: readonly { key: string; title?: string }[]
  /** Absent where the chat can't be changed. */
  onRestore?: (key: string) => void
}) {
  const [open, setOpen] = useState(false)
  if (dismissed.length === 0 || !onRestore) return null
  return (
    <>
      <Row
        icon={
          <ChevronDown
            aria-hidden
            className={open ? undefined : '-rotate-90'}
          />
        }
        label={`Show dismissed · ${dismissed.length}`}
        aria-expanded={open}
        onActivate={() => setOpen((current) => !current)}
      />
      {open
        ? dismissed.map(({ key, title }) => (
            <Row
              key={key}
              icon={<GitPullRequest aria-hidden />}
              label={title ?? key}
              suffix={title ? key : undefined}
              ariaLabel={`Show ${key} again`}
              onActivate={() => onRestore(key)}
              actions={
                <RowAction
                  label={`Show ${key} in the list again`}
                  tooltip="Show again"
                  onClick={() => onRestore(key)}
                >
                  <Eye aria-hidden />
                </RowAction>
              }
            />
          ))
        : null}
    </>
  )
}
