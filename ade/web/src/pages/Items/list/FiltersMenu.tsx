// From T3 Code (MIT), see ade/NOTICE.
import { Eye, FolderGit2, ListFilter, Tag, UserRound } from '@iii-workers/icons'
import { Button } from '@/components/shadcn/button'
import {
  DropdownMenu,
  DropdownMenuCheckboxItem,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuSub,
  DropdownMenuSubContent,
  DropdownMenuSubTrigger,
  DropdownMenuTrigger,
} from '@/components/ui/DropdownMenu'
import type { WorkerSource } from '../data/queries'
import type { ItemFilters, ItemKind } from '../types'
import { CandidateMenu } from './CandidateMenu'
import { MenuText, RadioSubmenu } from './MenuParts'
import { ALL, FIXED_FILTERS, fixedValue, MINE, STATES } from './options'
import { type ParsedQuery, withoutTyped } from './query'
import type { Seen } from './seen'
import {
  cleared,
  filterCount,
  filtersOf,
  mineOf,
  type View,
  withFilter,
} from './view'

const PEOPLE = [
  { field: 'author', label: 'Author', Icon: UserRound },
  { field: 'assignee', label: 'Assignee', Icon: UserRound },
  { field: 'reviewer', label: 'Reviewer', Icon: Eye },
] as const

/** The scopes the rows come from; two hosts can have the same one. */
export const placeNames = (seen: Seen, chosen: readonly string[]) =>
  [...new Set([...chosen, ...seen.places.map(({ scope }) => scope)])].sort(
    (a, b) => a.localeCompare(b),
  )

export function FiltersMenu({
  kind,
  view,
  typed,
  seen,
  workers,
  sources,
  onChange,
}: {
  kind: ItemKind
  view: View
  typed: ParsedQuery
  seen: Seen
  workers: readonly string[]
  /** Those the list asks: all, or the chosen one. */
  sources: readonly WorkerSource[]
  onChange: (view: View) => void
}) {
  const count = filterCount(view)
  // What is typed counts, so the menu shows it in place of its own value.
  const filters = filtersOf(view, typed)
  const set = <Name extends keyof ItemFilters>(
    name: Name,
    value: ItemFilters[Name] | undefined,
  ) =>
    onChange(
      withFilter(
        { ...view, query: withoutTyped(view.query, name) },
        name,
        value,
      ),
    )
  const places = placeNames(seen, view.places)
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button variant="secondary">
          <ListFilter aria-hidden />
          Filters
          {count > 0 ? (
            <span className="rounded-full bg-surface px-1.5 text-xs text-ink-faint tabular-nums">
              {count}
            </span>
          ) : null}
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" className="w-72">
        <RadioSubmenu
          label="State"
          value={view.state}
          options={STATES[kind]}
          sources={sources}
          onChange={(state) => onChange({ ...view, state })}
        />
        <RadioSubmenu
          label="Whose"
          value={mineOf(view, typed)}
          options={MINE[kind]}
          sources={sources}
          onChange={(mine) =>
            onChange({
              ...view,
              query: withoutTyped(view.query, 'mine'),
              mine,
            })
          }
        />
        <DropdownMenuSub>
          <DropdownMenuSubTrigger>
            <MenuText
              Icon={FolderGit2}
              label="Place"
              value={
                view.places.length > 1
                  ? `${view.places.length} chosen`
                  : (view.places[0] ?? 'All')
              }
            />
          </DropdownMenuSubTrigger>
          <DropdownMenuSubContent className="max-w-80">
            {places.map((place) => (
              <DropdownMenuCheckboxItem
                key={place}
                checked={view.places.includes(place)}
                closeOnClick={false}
                onCheckedChange={(on) =>
                  onChange({
                    ...view,
                    places: on
                      ? [...view.places, place]
                      : view.places.filter((one) => one !== place),
                  })
                }
              >
                <span dir="auto" className="truncate">
                  {place}
                </span>
              </DropdownMenuCheckboxItem>
            ))}
            <p className="px-1.5 py-1 text-xs text-ink-faint">
              {places.length > 0
                ? 'From the rows loaded'
                : 'No rows are loaded to take a place from'}
            </p>
          </DropdownMenuSubContent>
        </DropdownMenuSub>
        <DropdownMenuSeparator />
        {PEOPLE.map(({ field, label, Icon }) =>
          field === 'reviewer' && kind === 'issue' ? null : (
            <CandidateMenu
              key={field}
              kind={kind}
              field={field}
              needs={field}
              label={label}
              Icon={Icon}
              chosen={filters[field] ? [filters[field]] : []}
              seen={field === 'reviewer' ? [] : seen[field]}
              workers={workers}
              sources={sources}
              places={view.places}
              onChange={([id]) => set(field, id)}
            />
          ),
        )}
        <CandidateMenu
          kind={kind}
          field="label"
          needs="labels"
          label="Labels"
          Icon={Tag}
          chosen={filters.labels ?? []}
          several
          seen={seen.label}
          workers={workers}
          sources={sources}
          places={view.places}
          onChange={(labels) => set('labels', labels)}
        />
        {kind === 'pull_request'
          ? FIXED_FILTERS.map(({ name, label, options }) => (
              <RadioSubmenu
                key={name}
                label={label}
                value={String(filters[name] ?? ALL)}
                options={options}
                sources={sources}
                needs={{ in: 'filters', name }}
                onChange={(value) => set(name, fixedValue(name, value))}
              />
            ))
          : null}
        {count > 0 ? (
          <>
            <DropdownMenuSeparator />
            <DropdownMenuItem
              onClick={() =>
                onChange({ ...cleared(kind, view), query: view.query })
              }
            >
              Clear filters
            </DropdownMenuItem>
          </>
        ) : null}
      </DropdownMenuContent>
    </DropdownMenu>
  )
}
