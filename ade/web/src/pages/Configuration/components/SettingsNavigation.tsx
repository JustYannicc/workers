import {
  CornerDownLeft,
  type LucideIcon,
  Search,
  SearchX,
  Settings2,
  X,
} from '@iii-workers/icons'
import {
  type ReactNode,
  useDeferredValue,
  useEffect,
  useId,
  useMemo,
  useRef,
  useState,
} from 'react'
import { Button } from '@/components/shadcn/button'
import { Input } from '@/components/shadcn/input'
import { IconButton } from '@/components/ui/IconButton'
import { navRowVariants } from '@/components/ui/nav-row'
import { Pressable } from '@/components/ui/Pressable'
import { Skeleton } from '@/components/ui/Skeleton'
import { cn } from '@/lib/utils'
import {
  highlightRanges,
  type SettingsSearchField,
  type SettingsSearchIndex,
  type SettingsSearchResult,
  searchSettings,
  suggestSettingsQuery,
} from '../lib/settings-search'

export interface SettingsNavEntry {
  id: string
  label: string
  description: string
  /** Set where the label alone could mean two workers: which one it is. */
  technicalName?: string
  icon: LucideIcon
}

export interface SettingsNavItemView {
  key: string
  label: string
  icon: LucideIcon
  onSelect: () => void
}

export interface SettingsNavGroupView {
  heading: string
  headingHidden?: true
  items: SettingsNavItemView[]
}

interface SettingsNavigationProps {
  entries: SettingsNavEntry[]
  /** The groups of the sidebar, resolved to what is registered. */
  groups: SettingsNavGroupView[]
  /** The nav entry the open page belongs to. */
  selectedKey: string | null
  /** Every page and its fields; `searchIndex.docs` covers General too. */
  searchIndex: SettingsSearchIndex
  /** A search result was chosen: a page, or one field on it. */
  onSelectResult: (docId: string, field?: SettingsSearchField) => void
  isLoading: boolean
  isError: boolean
  errorMessage?: string
  /** The sidebar is the whole page (narrow flow). */
  narrow: boolean
  /** Leave settings and return to the workspace. */
  onClose?: () => void
}

/** Matched fields listed under a page before the rest fold into a count. */
const FIELDS_PER_RESULT = 3

type SearchOption =
  | { kind: 'page'; key: string; result: SettingsSearchResult }
  | {
      kind: 'field'
      key: string
      result: SettingsSearchResult
      field: SettingsSearchField
    }

/**
 * The settings sidebar, after Linear: "Back to app" at the top, a compact
 * search, then grouped single-line links with a small group label. Typing
 * swaps the groups for ranked results: each page that matches, with the
 * fields on it that matched, every one a direct link. Arrow keys move
 * through the results from the box, Enter opens the active one, Escape
 * clears, and `/` focuses the box from anywhere in settings. Nothing here
 * animates; selection and hover are instant colour changes.
 */
export function SettingsNavigation({
  entries,
  groups,
  selectedKey,
  searchIndex,
  onSelectResult,
  isLoading,
  isError,
  errorMessage,
  narrow,
  onClose,
}: SettingsNavigationProps) {
  const [query, setQuery] = useState('')
  const deferredQuery = useDeferredValue(query)
  const searchRef = useRef<HTMLInputElement | null>(null)
  const listId = useId()
  const searching = query.trim().length > 0

  const results = useMemo(
    () => searchSettings(searchIndex, deferredQuery),
    [searchIndex, deferredQuery],
  )
  const suggestion = useMemo(
    () =>
      results.length === 0 && deferredQuery.trim()
        ? suggestSettingsQuery(searchIndex, deferredQuery)
        : null,
    [results.length, searchIndex, deferredQuery],
  )
  const options = useMemo<SearchOption[]>(
    () =>
      results.flatMap((result) => [
        { kind: 'page' as const, key: result.doc.id, result },
        ...result.fields.slice(0, FIELDS_PER_RESULT).map((hit) => ({
          kind: 'field' as const,
          key: `${result.doc.id}/${hit.field.key}`,
          result,
          field: hit.field,
        })),
      ]),
    [results],
  )
  const icons = useMemo(() => {
    const map = new Map<string, LucideIcon>()
    for (const entry of entries) map.set(entry.id, entry.icon)
    for (const group of groups)
      for (const item of group.items) map.set(item.key, item.icon)
    return map
  }, [entries, groups])

  const [active, setActive] = useState(0)
  // A new result set starts on its best match.
  // biome-ignore lint/correctness/useExhaustiveDependencies: reset per result set.
  useEffect(() => setActive(0), [options])
  const activeOption = options[Math.min(active, options.length - 1)]
  const optionId = (index: number) => `${listId}-option-${index}`

  // `/` focuses the search from anywhere in settings that is not a field.
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== '/' || event.metaKey || event.ctrlKey || event.altKey)
        return
      const target = event.target as HTMLElement | null
      if (
        target?.closest(
          'input, textarea, select, [contenteditable=""], [contenteditable="true"]',
        )
      )
        return
      const input = searchRef.current
      if (!input?.isConnected) return
      event.preventDefault()
      input.focus()
      input.select()
    }
    window.addEventListener('keydown', onKeyDown)
    return () => window.removeEventListener('keydown', onKeyDown)
  }, [])

  const choose = (option: SearchOption | undefined) => {
    if (!option) return
    onSelectResult(
      option.result.doc.id,
      option.kind === 'field' ? option.field : undefined,
    )
  }
  const clear = () => {
    setQuery('')
    searchRef.current?.focus()
  }

  return (
    <aside
      className={cn(
        'flex min-h-0 flex-col bg-sidebar outline-none',
        narrow ? 'min-w-0 flex-1' : 'w-60 shrink-0 border-e border-border',
      )}
      aria-label="Settings navigation"
      // On a phone the menu is the whole page and takes the first focus.
      data-settings-focus-root={narrow ? '' : undefined}
      tabIndex={-1}
    >
      <div className="shrink-0 p-2 pb-0">
        {narrow ? (
          <div className="flex h-10 items-center ps-2 text-sm font-medium text-foreground">
            <h1>Settings</h1>
            {onClose ? (
              <Button
                variant="ghost"
                size="icon-sm"
                onClick={onClose}
                className="ms-auto"
                aria-label="Close settings"
              >
                <X aria-hidden />
              </Button>
            ) : null}
          </div>
        ) : null}
        <div className="flex h-8 items-center gap-2 rounded-md px-2 text-sm font-medium text-muted-foreground hover:bg-surface-hover pointer-coarse:h-11">
          <Search className="size-4 shrink-0" aria-hidden />
          <Input
            ref={searchRef}
            type="search"
            name="settings-search"
            role="combobox"
            aria-expanded={searching && options.length > 0}
            aria-controls={listId}
            aria-autocomplete="list"
            aria-activedescendant={
              searching && activeOption
                ? optionId(options.indexOf(activeOption))
                : undefined
            }
            value={query}
            onChange={(event) => setQuery(event.currentTarget.value)}
            placeholder="Search"
            aria-label="Search settings"
            aria-keyshortcuts="/"
            autoComplete="off"
            spellCheck={false}
            className="h-auto min-w-0 flex-1 rounded-none border-0 bg-transparent p-0 text-sm font-medium text-foreground shadow-none placeholder:text-muted-foreground focus-visible:ring-0 dark:bg-transparent [&::-webkit-search-cancel-button]:hidden"
            onKeyDown={(event) => {
              if (event.key === 'Escape' && query) {
                // Clear first; a second Escape closes settings.
                event.preventDefault()
                event.stopPropagation()
                setQuery('')
                return
              }
              if (!searching || options.length === 0) return
              if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
                event.preventDefault()
                const step = event.key === 'ArrowDown' ? 1 : -1
                setActive(
                  (current) =>
                    (current + step + options.length) % options.length,
                )
              } else if (event.key === 'Enter') {
                event.preventDefault()
                choose(activeOption)
              }
            }}
          />
          {query ? (
            <IconButton
              label="Clear settings search"
              tooltip={false}
              size="xs"
              onClick={clear}
              className="relative shrink-0"
            >
              <span
                className="pointer-events-none absolute left-1/2 top-1/2 size-[max(100%,3rem)] -translate-1/2 pointer-fine:hidden"
                aria-hidden="true"
              />
              <X className="size-4" aria-hidden />
            </IconButton>
          ) : (
            <kbd
              className="pointer-events-none flex h-5 min-w-5 items-center justify-center rounded-sm bg-muted px-1 font-inter text-xs text-muted-foreground pointer-coarse:hidden"
              aria-hidden
            >
              /
            </kbd>
          )}
        </div>
      </div>

      <nav
        className="min-h-0 flex-1 overflow-y-auto overscroll-contain p-2"
        aria-label={searching ? 'Settings search results' : 'Settings sections'}
      >
        {searching ? (
          isLoading ? (
            <NavGroup label="Results">
              <NavigationLoading />
            </NavGroup>
          ) : options.length > 0 ? (
            <NavGroup
              label="Results"
              aside={
                <span
                  className="tabular-nums text-ink-ghost"
                  aria-live="polite"
                  aria-atomic="true"
                >
                  <span className="sr-only">
                    {results.length === 1
                      ? '1 page'
                      : `${results.length} pages`}{' '}
                    match
                  </span>
                  <span aria-hidden>{results.length}</span>
                </span>
              }
              listbox={{ id: listId, label: 'Settings search results' }}
            >
              {options.map((option, index) => {
                const isActive = option === activeOption
                const docId = option.result.doc.id
                const current = selectedKey === docId
                const nav = entries.find((entry) => entry.id === docId)
                const more =
                  option.kind === 'page'
                    ? option.result.fields.length - FIELDS_PER_RESULT
                    : 0
                return option.kind === 'page' ? (
                  <ResultRow
                    key={option.key}
                    id={optionId(index)}
                    active={isActive}
                    selected={current}
                    onChoose={() => choose(option)}
                    onHover={() => setActive(index)}
                  >
                    <PageIcon
                      icon={icons.get(docId) ?? Settings2}
                      selected={current}
                    />
                    <span className="min-w-0 flex-1 truncate">
                      <Highlight
                        text={nav?.label ?? option.result.doc.name}
                        query={deferredQuery}
                      />
                      {nav?.technicalName ? (
                        <span className="text-ink-ghost">
                          {' · '}
                          {nav.technicalName}
                        </span>
                      ) : null}
                    </span>
                    {more > 0 ? (
                      <span className="shrink-0 text-sm tabular-nums text-ink-ghost">
                        +{more}
                      </span>
                    ) : isActive ? (
                      <ReturnHint />
                    ) : null}
                  </ResultRow>
                ) : (
                  <ResultRow
                    key={option.key}
                    id={optionId(index)}
                    active={isActive}
                    selected={false}
                    field
                    onChoose={() => choose(option)}
                    onHover={() => setActive(index)}
                  >
                    {/* The setting first, its section after: a narrow
 sidebar truncates the trail, never the name. */}
                    <span
                      className="min-w-0 flex-1 truncate"
                      title={[...option.field.trail, option.field.label].join(
                        ' › ',
                      )}
                    >
                      <Highlight
                        text={option.field.label}
                        query={deferredQuery}
                      />
                      {option.field.trail.length > 0 ? (
                        <span className="text-ink-ghost">
                          {' · '}
                          {option.field.trail.join(' › ')}
                        </span>
                      ) : null}
                    </span>
                    {isActive ? <ReturnHint /> : null}
                  </ResultRow>
                )
              })}
            </NavGroup>
          ) : (
            <SearchEmptyState
              query={query.trim()}
              suggestion={suggestion}
              onSuggest={(next) => {
                setQuery(next)
                searchRef.current?.focus()
              }}
              onClear={clear}
            />
          )
        ) : (
          <div className="flex flex-col gap-4">
            {groups.map((group) => (
              <NavGroup
                key={group.heading}
                label={group.heading}
                labelHidden={group.headingHidden}
              >
                {group.items.map((item) => (
                  <NavItem
                    key={item.key}
                    icon={item.icon}
                    label={item.label}
                    selected={selectedKey === item.key}
                    onClick={item.onSelect}
                  />
                ))}
              </NavGroup>
            ))}
            {isError ? (
              <p className="px-2 text-xs leading-normal text-destructive">
                {errorMessage ?? 'Could not load worker settings.'}
              </p>
            ) : null}
          </div>
        )}
      </nav>
    </aside>
  )
}

function NavGroup({
  label,
  labelHidden = false,
  aside,
  listbox,
  children,
}: {
  label: string
  /** Read out, but set apart on screen by space alone. */
  labelHidden?: boolean
  aside?: ReactNode
  /** Render the rows as the search box's listbox instead of a list. */
  listbox?: { id: string; label: string }
  children: ReactNode
}) {
  return (
    <div className="flex flex-col gap-1">
      <h2
        className={cn(
          'flex items-baseline gap-2 px-2 text-xs font-medium text-muted-foreground/80',
          labelHidden && 'sr-only',
        )}
      >
        {label}
        {aside}
      </h2>
      {listbox ? (
        <div
          id={listbox.id}
          role="listbox"
          aria-label={listbox.label}
          className="flex flex-col gap-0.5"
        >
          {children}
        </div>
      ) : (
        // biome-ignore lint/a11y/noRedundantRoles: list-none removes native list semantics in Safari/VoiceOver.
        <ul role="list" className="flex list-none flex-col gap-1">
          {children}
        </ul>
      )}
    </div>
  )
}

interface NavItemProps {
  icon: LucideIcon
  label: string
  title?: string
  selected: boolean
  onClick: () => void
}

/* The shared navigation row (nav-row.ts), with the settings' 15px labels. */
const ROW_BASE = cn(navRowVariants(), 'gap-2 leading-5 select-none')

function NavItem({
  icon: Icon,
  label,
  title,
  selected,
  onClick,
}: NavItemProps) {
  return (
    <li>
      <Pressable
        onClick={onClick}
        title={title}
        aria-current={selected ? 'page' : undefined}
        data-active={selected || undefined}
        className={cn(ROW_BASE, 'h-8 font-medium text-sm pointer-coarse:h-11')}
      >
        <PageIcon icon={Icon} selected={selected} />
        <span className="min-w-0 flex-1 truncate">{label}</span>
      </Pressable>
    </li>
  )
}

function PageIcon({
  icon: Icon,
  selected,
}: {
  icon: LucideIcon
  selected: boolean
}) {
  return (
    <Icon
      className={cn(
        'size-4 shrink-0',
        selected ? 'text-foreground' : 'text-muted-foreground ',
      )}
      aria-hidden
    />
  )
}

/**
 * One result: a listbox option driven from the search box (arrows move the
 * active row, Enter opens it), still a plain click target for the pointer.
 * Field rows sit indented under their page, in the body size.
 */
function ResultRow({
  id,
  active,
  selected,
  field = false,
  onChoose,
  onHover,
  children,
}: {
  id: string
  active: boolean
  selected: boolean
  field?: boolean
  onChoose: () => void
  onHover: () => void
  children: ReactNode
}) {
  const ref = useRef<HTMLDivElement | null>(null)
  useEffect(() => {
    if (active) ref.current?.scrollIntoView({ block: 'nearest' })
  }, [active])
  return (
    <div
      ref={ref}
      id={id}
      role="option"
      tabIndex={-1}
      aria-selected={active}
      aria-current={selected ? 'page' : undefined}
      // Keep focus in the search box, so typing can carry on after a click.
      onPointerDown={(event) => event.preventDefault()}
      onPointerMove={onHover}
      onClick={onChoose}
      onKeyDown={(event) => {
        if (event.key !== 'Enter' && event.key !== ' ') return
        event.preventDefault()
        onChoose()
      }}
      data-active={selected || undefined}
      className={cn(
        ROW_BASE,
        'cursor-default',
        field
          ? 'h-8 pl-8.5 text-sm pointer-coarse:h-10'
          : 'h-9 text-sm pointer-coarse:h-11',
        active &&
          !selected &&
          'bg-sidebar-accent/60 text-sidebar-accent-foreground',
      )}
    >
      {children}
    </div>
  )
}

function ReturnHint() {
  return (
    <CornerDownLeft
      className="size-4 shrink-0 text-ink-ghost pointer-coarse:hidden"
      aria-hidden
    />
  )
}

/** `text` with the query's word-start matches set in the strong ink. */
function Highlight({ text, query }: { text: string; query: string }) {
  const ranges = highlightRanges(text, query)
  if (ranges.length === 0) return <>{text}</>
  const parts: ReactNode[] = []
  let at = 0
  for (const [start, end] of ranges) {
    if (start > at) parts.push(text.slice(at, start))
    parts.push(
      <mark key={start} className="bg-transparent font-medium text-foreground">
        {text.slice(start, end)}
      </mark>,
    )
    at = end
  }
  if (at < text.length) parts.push(text.slice(at))
  return <>{parts}</>
}

/**
 * Nothing matched: say so in the query's own words, offer the nearest
 * spelling when there is one, and give the way back.
 */
function SearchEmptyState({
  query,
  suggestion,
  onSuggest,
  onClear,
}: {
  query: string
  suggestion: string | null
  onSuggest: (next: string) => void
  onClear: () => void
}) {
  return (
    <div
      className="flex flex-col items-center px-3 pt-8 pb-4 text-center"
      role="status"
    >
      <div className="mb-4 flex size-11 items-center justify-center rounded-lg border border-border bg-card shadow-xs">
        <SearchX className="size-5 text-muted-foreground" aria-hidden />
      </div>
      <p className="max-w-full text-sm font-medium leading-5 text-foreground [overflow-wrap:anywhere]">
        No results for “{query}”
      </p>
      {suggestion ? (
        <p className="mt-1.5 text-sm leading-5 text-muted-foreground">
          Did you mean{' '}
          <Pressable
            onClick={() => onSuggest(suggestion)}
            className="rounded-sm font-medium text-foreground underline decoration-ink-ghost underline-offset-2 hover:decoration-foreground"
          >
            {suggestion}
          </Pressable>
          ?
        </p>
      ) : (
        <p className="mt-1.5 text-pretty text-sm leading-5 text-muted-foreground">
          Search matches page names and the settings on them, like “theme” or
          “port”.
        </p>
      )}
      <Button
        type="button"
        variant="outline"
        className="mt-4"
        onClick={onClear}
      >
        Clear search
      </Button>
    </div>
  )
}

function NavigationLoading() {
  return (
    <>
      {[0, 1, 2].map((item) => (
        <li key={item} className="flex h-9 items-center gap-2.5 px-2">
          <Skeleton className="size-4 shrink-0" />
          <Skeleton className="h-4 w-32" />
        </li>
      ))}
    </>
  )
}
