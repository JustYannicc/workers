import { ChevronLeft, X } from '@iii-workers/icons'
import { type HTMLMotionProps, motion } from 'motion/react'
import * as React from 'react'
import { Button } from '@/components/shadcn/button'
import { Pressable } from '@/components/ui/Pressable'
import { cn } from '@/lib/utils'
import type { SettingsPageId } from '../lib/settings-pages'
import { useSettingsClose, useSettingsPageId } from './settings-frame'

function hasContent(value: React.ReactNode): boolean {
  return React.Children.toArray(value).length > 0
}

/* The settings page vocabulary, after T3 Code's settingsLayout (MIT,
 Copyright (c) 2026 T3 Tools Inc.): a breadcrumb bar, one centred column,
 and per section a small heading over one hairline card of rows. A row is
 14px medium over 12px muted, with its control on the right. */

const GUTTER = 'px-5 sm:px-6'

export const SETTINGS_COLUMN = 'mx-auto w-full max-w-4xl'

/* A settings search result lands on its row and tints it for a moment
   (`data-search-flash`, set by the search). */
const SEARCH_FLASH =
  'transition-[background-color] duration-500 ease-out [--search-flash:var(--accent)]'

interface SettingsPageHeaderProps {
  title: React.ReactNode
  /** Sits after the title on the same line: a dirty dot. */
  titleAside?: React.ReactNode
  /** Which worker it is, where the title alone could mean two. */
  technicalName?: string
  /** Between "Settings" and the title. */
  parent?: { label: string; onOpen: () => void }
  /** Read out with the page, not drawn: the rows say what they do. */
  description?: React.ReactNode
  /** Narrow flow only: return to the settings list. */
  onBack?: () => void
  className?: string
}

export function SettingsPageHeader({
  title,
  titleAside,
  technicalName,
  parent,
  description,
  onBack,
  className,
}: SettingsPageHeaderProps) {
  const onClose = useSettingsClose()
  return (
    <header
      className={cn(
        'sticky top-0 z-10 flex h-12 shrink-0 items-center gap-1.5 border-b border-border bg-background ps-5 pe-2 text-sm',
        onBack && 'ps-2',
        className,
      )}
    >
      {onBack ? (
        <Button
          variant="ghost"
          size="icon-sm"
          onClick={onBack}
          aria-label="All settings"
        >
          <ChevronLeft aria-hidden />
        </Button>
      ) : (
        <>
          <span className="text-muted-foreground">Settings</span>
          <span className="px-1 text-muted-foreground/60" aria-hidden>
            /
          </span>
        </>
      )}
      {parent ? (
        <>
          <Pressable
            onClick={parent.onOpen}
            className="shrink-0 rounded-sm text-muted-foreground hover:text-foreground"
          >
            {parent.label}
          </Pressable>
          <span className="px-1 text-muted-foreground/60" aria-hidden>
            /
          </span>
        </>
      ) : null}
      <h1 className="truncate font-medium text-foreground">{title}</h1>
      {technicalName ? (
        <span
          data-technical-name=""
          className="min-w-0 truncate text-xs text-muted-foreground"
        >
          {technicalName}
        </span>
      ) : null}
      {titleAside}
      {hasContent(description) ? (
        <p className="sr-only">{description}</p>
      ) : null}
      {onClose ? (
        <Button
          variant="ghost"
          size="icon-sm"
          className="ms-auto"
          onClick={onClose}
          aria-label="Close settings"
        >
          <X aria-hidden />
        </Button>
      ) : null}
    </header>
  )
}

export function SettingsPageBody({
  className,
  ...props
}: React.HTMLAttributes<HTMLDivElement>) {
  return (
    <div
      className={cn(
        SETTINGS_COLUMN,
        GUTTER,
        'flex flex-col gap-8 pt-6 pb-12',
        className,
      )}
      {...props}
    />
  )
}

export interface SettingsSectionProps
  extends Omit<React.HTMLAttributes<HTMLElement>, 'title'> {
  title: React.ReactNode
  description?: React.ReactNode
  /** The page it is on. A section that names none is on General. */
  page?: SettingsPageId
}

export function SettingsSection({
  title,
  description,
  page = 'general',
  className,
  children,
  ...props
}: SettingsSectionProps) {
  const id = React.useId()
  const titleId = `${id}-title`
  const descriptionId = `${id}-description`
  const hasDescription = hasContent(description)
  // Outside the settings pages (a story, a dialog) every section draws.
  const openPage = useSettingsPageId()
  if (openPage && openPage !== page) return null
  return (
    <section
      aria-labelledby={titleId}
      aria-describedby={hasDescription ? descriptionId : undefined}
      className={cn('flex min-w-0 scroll-mt-18 flex-col', className)}
      {...props}
    >
      <h2
        id={titleId}
        className={cn(
          'flex min-h-7 items-center rounded-sm px-3 text-base font-semibold text-foreground sm:px-4',
          SEARCH_FLASH,
          '[[data-search-flash]>&]:bg-(--search-flash)',
        )}
      >
        {title}
      </h2>
      {hasDescription ? (
        <p
          id={descriptionId}
          className="px-3 text-pretty text-xs leading-normal text-muted-foreground sm:px-4"
        >
          {description}
        </p>
      ) : null}
      <div className="mt-2.5 flex min-w-0 flex-col gap-4">{children}</div>
    </section>
  )
}

/** The bordered group that holds a section's rows, divided by hairlines. */
export function SettingsList({
  className,
  // `list-none` strips native list semantics in Safari/VoiceOver; the explicit
  // role restores them.
  role = 'list',
  ...props
}: React.HTMLAttributes<HTMLUListElement>) {
  return (
    <ul
      role={role}
      className={cn(
        'min-w-0 list-none rounded-xl border border-border/60 bg-card/40 shadow-xs',
        '[&>*+*]:border-t [&>*+*]:border-border/50',
        className,
      )}
      {...props}
    />
  )
}

export type SettingsRowLayout = 'auto' | 'inline' | 'stacked'

export interface SettingsRowProps
  extends Omit<HTMLMotionProps<'li'>, 'children' | 'title' | 'layout'> {
  label: React.ReactNode
  description?: React.ReactNode
  /** A quiet current value under the description, in tabular figures. */
  meta?: React.ReactNode
  /** The row's control, on the trailing edge. */
  control?: React.ReactNode
  /** A secondary action composed after `control`. */
  action?: React.ReactNode
  /** `auto` stacks the trailing slot when the row is narrower than 32rem. */
  layout?: SettingsRowLayout
}

/**
 * One setting: label and description on the left, its control on the right.
 * A `motion.li`, so a row that appears conditionally can fade in; rows that
 * are always there render still (`initial={false}` is the default).
 */
export function SettingsRow({
  label,
  description,
  meta,
  control,
  action,
  layout = 'auto',
  className,
  initial = false,
  ...props
}: SettingsRowProps) {
  const hasTrailing = hasContent(control) || hasContent(action)
  const twoColumns = hasTrailing && layout !== 'stacked'
  return (
    <motion.li
      data-layout={layout}
      initial={initial}
      className={cn(
        '@container min-w-0',
        SEARCH_FLASH,
        'first:rounded-t-[inherit] last:rounded-b-[inherit] data-search-flash:bg-(--search-flash)',
        className,
      )}
      {...props}
    >
      <div
        className={cn(
          'flex min-w-0 flex-col gap-3 px-3 py-3 sm:px-4',
          twoColumns && layout === 'inline'
            ? 'flex-row items-center justify-between gap-8'
            : twoColumns
              ? '@[32rem]:flex-row @[32rem]:items-center @[32rem]:justify-between @[32rem]:gap-8'
              : null,
        )}
      >
        <div className="min-w-0 flex-1">
          <div className="flex min-h-5 items-center text-sm font-medium text-foreground [overflow-wrap:anywhere]">
            {label}
          </div>
          {hasContent(description) ? (
            <div className="mt-1 max-w-2xl text-pretty text-xs leading-normal text-muted-foreground [overflow-wrap:anywhere]">
              {description}
            </div>
          ) : null}
          {hasContent(meta) ? (
            <div className="mt-1 text-xs leading-normal tabular-nums text-muted-foreground">
              {meta}
            </div>
          ) : null}
        </div>
        {hasTrailing ? (
          <div className="flex min-w-0 max-w-full shrink-0 items-center gap-2">
            {control}
            {action}
          </div>
        ) : null}
      </div>
    </motion.li>
  )
}
