import { usePaneState } from '@iii-dev/console-ui/hooks'
import { CircleDot, GitPullRequest, RefreshCw } from '@iii-workers/icons'
import { useIsFetching, useQueryClient } from '@tanstack/react-query'
import { EmptyState } from '@/components/ui/EmptyState'
import { IconButton } from '@/components/ui/IconButton'
import {
  PageBody,
  PageHeader,
  PageMain,
  PageShell,
} from '@/components/ui/PageChrome'
import { useContainerNarrow } from '@/hooks/use-container-narrow'
import { cn } from '@/lib/utils'
import { useItemSources, useItemsChange, useItemWorkers } from './data/queries'
import { ItemDetail } from './detail/ItemDetail'
import { ItemsList } from './list/ItemsList'
import type { ItemKind, ItemRow } from './types'

/** Below this width an open item takes the list's place. */
const NARROW = 860

const PAGES = {
  pull_request: { title: 'Pull requests', icon: GitPullRequest },
  issue: { title: 'Issues', icon: CircleDot },
} as const

export interface ItemsPageProps {
  kind: ItemKind
  visible: boolean
  paneId: string
  onRequestClose: () => void
}

/**
 * The pull requests page and the issues page: what is open on every service a
 * worker has lists for, and beside it the one somebody picked. The only way
 * into this folder.
 */
export default function ItemsPage({
  kind,
  visible,
  paneId,
  onRequestClose,
}: ItemsPageProps) {
  const queries = useQueryClient()
  const { workers, isPending, error, refetch } = useItemWorkers()
  const { sources, failed } = useItemSources(kind, workers)
  useItemsChange(kind, workers, visible)
  const reading = useIsFetching({ queryKey: ['items'] }) > 0
  const [open, setOpen] = usePaneState<ItemRow | null>(
    `items:${kind}:${paneId}`,
    null,
  )
  const [shellRef, narrow] = useContainerNarrow(NARROW)
  const { title, icon: Icon } = PAGES[kind]

  return (
    <PageShell ref={shellRef}>
      <PageHeader
        icon={<Icon />}
        title={title}
        actions={
          <IconButton
            label="Look again"
            disabled={reading || workers.length === 0}
            onClick={() =>
              void queries.invalidateQueries({ queryKey: ['items'] })
            }
          >
            <RefreshCw className={cn(reading && 'motion-safe:animate-spin')} />
          </IconButton>
        }
        onClose={onRequestClose}
      />
      <PageBody>
        {workers.length === 0 ? (
          <PageMain>
            {isPending ? null : error ? (
              <EmptyState
                title="Could not ask which services are connected"
                description={error.message}
                action={{ label: 'Try again', onClick: () => void refetch() }}
              />
            ) : (
              <EmptyState
                icon={Icon}
                title="No service with this list is connected"
                description="Install the worker for GitHub, GitLab or another service, and what is open there shows here."
              />
            )}
          </PageMain>
        ) : (
          <>
            {/* Kept while an item covers it: its place and its filters. */}
            <PageMain
              className={cn(
                open && (narrow ? 'hidden' : 'max-w-120 min-w-80 basis-2/5'),
              )}
            >
              <ItemsList
                kind={kind}
                workers={workers}
                sources={sources}
                sourceProblems={failed}
                visible={visible && !(open && narrow)}
                selectedId={open?.id ?? null}
                onSelect={setOpen}
              />
            </PageMain>
            {open ? (
              <PageMain>
                <ItemDetail
                  key={open.id}
                  worker={open.worker}
                  id={open.id}
                  row={open}
                  visible={visible}
                  onClose={() => setOpen(null)}
                />
              </PageMain>
            ) : null}
          </>
        )}
      </PageBody>
    </PageShell>
  )
}
