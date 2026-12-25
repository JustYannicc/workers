// From T3 Code (MIT), see ade/NOTICE.
import {
  Check,
  Copy,
  Ellipsis,
  ExternalLink,
  GitMerge,
  Link,
  MessageSquare,
  RefreshCw,
  X,
} from '@iii-workers/icons'
import { Fragment } from 'react'
import { Badge } from '@/components/shadcn/badge'
import { Button } from '@/components/shadcn/button'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from '@/components/shadcn/dropdown-menu'
import { IconButton } from '@/components/ui/IconButton'
import { copyTextToClipboard } from '@/lib/clipboard'
import { cn } from '@/lib/utils'
import { Hint } from '../list/hint'
import { stateLook } from '../list/presentation'
import type { ItemAction } from '../types'
import {
  findAction,
  menuGroups,
  opensDialog,
  primaryOf,
  wordsOf,
} from './allowed-actions'
import { ChatActions } from './chat/ChatActions'
import { REVIEW, useDraft } from './drafts'
import { useDrafts } from './files/review-drafts'
import { useItemActions } from './item-actions'
import { MainMergeButton, MergeMenu, type Method, useMethod } from './merging'
import { ServiceLink, webUrl } from './ServiceLink'

function PrimaryAction({ method }: { method: Method }) {
  const { answer, service, busy, start } = useItemActions()
  const primary = primaryOf(answer)
  if (!primary) return null
  if (primary.kind === 'state') {
    const { Icon, label, tone } = stateLook(answer.item)
    return (
      <Badge variant="outline">
        <span className={cn('inline-flex items-center gap-1', tone)}>
          <Icon aria-hidden className="size-4" />
          {label}
        </span>
      </Badge>
    )
  }
  if (primary.kind === 'waits')
    return (
      <Hint
        label={`${service} merges it by itself once nothing is missing. What is pushed until then goes in too.`}
      >
        <Badge variant="secondary">
          <GitMerge aria-hidden />
          {primary.inQueue ? 'In the merge queue' : 'Auto-merge is on'}
        </Badge>
      </Hint>
    )
  if (primary.kind === 'conflicts')
    return (
      <ServiceLink
        size="xs"
        variant="secondary"
        aria-label={`Resolve conflicts on ${service}`}
      >
        Resolve conflicts
        <span className="@max-md/item:hidden"> on {service}</span>
        <ExternalLink aria-hidden />
      </ServiceLink>
    )
  if (primary.kind === 'merge')
    return (
      <MainMergeButton
        does={primary.does}
        action={primary.action}
        method={method.method}
      />
    )
  const { action } = primary
  const why = action.blocked?.why
  const button = (
    <Button
      size="xs"
      aria-disabled={why ? true : undefined}
      aria-description={why}
      disabled={!!busy}
      onClick={why ? undefined : () => start(action)}
    >
      {busy === action ? 'Working…' : wordsOf(action).label}
    </Button>
  )
  return why ? <Hint label={why}>{button}</Hint> : button
}

/** Approving, or the way back to a review that was begun. */
function ApproveAction({ onFinishReview }: { onFinishReview: () => void }) {
  const { answer, drafts, busy, ask } = useItemActions()
  const [summary] = useDraft(drafts, REVIEW)
  const { comments } = useDrafts(drafts)
  const approve = findAction(answer.can, 'approve')
  const { category } = answer.item.state
  if (category !== 'open' && category !== 'draft') return null
  if (
    (summary.trim() || comments.length > 0) &&
    (approve || findAction(answer.can, 'review'))
  )
    return (
      <Button size="xs" variant="secondary" onClick={onFinishReview}>
        <MessageSquare aria-hidden />
        <span className="@max-md/item:sr-only">Finish review</span>
      </Button>
    )
  if (findAction(answer.can, 'unapprove'))
    return (
      <Badge variant="outline">
        <Check aria-hidden />
        You approved
      </Badge>
    )
  if (!approve) return null
  const why = approve.blocked?.why
  const button = (
    <Button
      size="xs"
      variant="secondary"
      aria-disabled={why ? true : undefined}
      aria-description={why}
      disabled={!!busy}
      onClick={why ? undefined : () => ask({ action: approve, filled: {} })}
    >
      <Check aria-hidden />
      Approve
    </Button>
  )
  return why ? <Hint label={why}>{button}</Hint> : button
}

function MenuAction({ action }: { action: ItemAction }) {
  const { busy, start } = useItemActions()
  const { label, danger } = wordsOf(action)
  const why = action.blocked?.why
  const more = opensDialog(action) && !label.endsWith('…') ? '…' : ''
  return (
    <DropdownMenuItem
      variant={danger ? 'destructive' : 'default'}
      disabled={!!busy || !!why}
      onClick={() => start(action)}
    >
      <span className="flex max-w-64 min-w-0 flex-col">
        <span>
          {label}
          {more}
        </span>
        {why ? <span className="text-xs text-ink-faint">{why}</span> : null}
      </span>
    </DropdownMenuItem>
  )
}

function ActionsMenu({
  method,
  onRefresh,
}: {
  method: Method
  onRefresh: () => void
}) {
  const { answer, service } = useItemActions()
  const { url, label } = answer.item
  const href = webUrl(url)
  return (
    <DropdownMenu>
      <DropdownMenuTrigger
        render={
          <IconButton label="More" size="xs">
            <Ellipsis />
          </IconButton>
        }
      />
      <DropdownMenuContent align="end">
        <DropdownMenuItem onClick={onRefresh}>
          <RefreshCw aria-hidden />
          Look again
        </DropdownMenuItem>
        {href ? (
          <DropdownMenuItem
            render={<a href={href} target="_blank" rel="noopener noreferrer" />}
          >
            <ExternalLink aria-hidden />
            Open on {service}
          </DropdownMenuItem>
        ) : null}
        <DropdownMenuItem onClick={() => void copyTextToClipboard(url)}>
          <Link aria-hidden />
          Copy link
        </DropdownMenuItem>
        <DropdownMenuItem onClick={() => void copyTextToClipboard(label)}>
          <Copy aria-hidden />
          Copy {label}
        </DropdownMenuItem>
        <MergeMenu method={method} />
        {menuGroups(answer).map((group) => (
          <Fragment key={group[0].action}>
            <DropdownMenuSeparator />
            {group.map((action) => (
              <MenuAction
                key={action.action + JSON.stringify(action.input)}
                action={action}
              />
            ))}
          </Fragment>
        ))}
      </DropdownMenuContent>
    </DropdownMenu>
  )
}

/** On the right of the crumbs. */
export function HeaderActions({
  reading,
  onRefresh,
  onFinishReview,
  onClose,
}: {
  reading: boolean
  onRefresh: () => void
  onFinishReview: () => void
  onClose: () => void
}) {
  const { busy } = useItemActions()
  const method = useMethod()
  return (
    <div className="flex shrink-0 items-center gap-1.5">
      <span
        role="status"
        className="flex min-w-0 items-center gap-1.5 text-xs text-ink-faint"
      >
        {busy ? (
          <span className="truncate @max-md/item:sr-only">
            Sending “{wordsOf(busy).label.replace(/…$/, '')}”
          </span>
        ) : null}
        <RefreshCw
          role="img"
          aria-label={busy ? 'On its way' : 'Reading'}
          className={cn(
            'size-4 shrink-0 motion-safe:animate-spin',
            !reading && !busy && 'invisible',
          )}
        />
      </span>
      <ApproveAction onFinishReview={onFinishReview} />
      <PrimaryAction method={method} />
      <ChatActions />
      <ActionsMenu method={method} onRefresh={onRefresh} />
      <IconButton label="Close" size="xs" onClick={onClose}>
        <X />
      </IconButton>
    </div>
  )
}
