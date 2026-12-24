import { LayoutGrid } from '@iii-workers/icons'
import { type ReactNode, useEffect, useRef, useState } from 'react'
import { Button } from '@/components/shadcn/button'
import { formatBinding } from '@/lib/keybindings/bindings'
import { accountOf, useProviderAccounts } from '@/lib/provider-accounts'
import { cn } from '@/lib/utils'
import type { ThinkingLevel } from '@/types/chat'
import { providerForModel } from '../model-picker-presentation'
import { effortStopLabel } from '../ReasoningEffortSlider'
import { AutomaticRow } from './AutomaticRow'
import { EffortColumn, focusEffortLevel } from './EffortColumn'
import { EffortFooter } from './EffortFooter'
import { EmptyList } from './EmptyList'
import { FavoriteList } from './FavoriteList'
import { HarnessRail } from './HarnessRail'
import { ModelRow } from './ModelRow'
import { OlderRow } from './OlderRow'
import { PickerNote } from './PickerNote'
import { PickerSearch } from './PickerSearch'
import { ProviderRow } from './ProviderRow'
import { NUMBERED_ROWS, pickerKeys } from './picker-keys'
import {
  automaticRow,
  emptyList,
  FAVORITES_TAB,
  fromTwoProviders,
  type HarnessList,
  harnessRows,
  isFavorite,
  isHeading,
  isWalkable,
  type ModelRowData,
  noteOf,
  type PickerRow,
  searchRows,
  type WalkableRow,
  whyNot,
  xaiNotice,
} from './picker-list'
import type { ModelPanelProps } from './types'
import { usePickerFavorites } from './use-picker-favorites'

/**
 * The model picker: harnesses down the left, that harness's models beside
 * them, how hard the model thinks on the right, and a search over all of it
 * on top. The caret stays in the search; Up and Down walk the models, Left
 * and Right go to the columns beside them, a number picks a row.
 */
export function ModelPanel({
  harness,
  value,
  lists,
  stateOf,
  choice,
  lockedReason = null,
  switching = false,
  modelless,
  efforts,
  thinkingLevel,
  onThinkingLevelChange,
  effortOf,
  showEffort,
  speed,
  onPick,
  onPickHarness,
  onClose,
  automatic,
  unavailable,
  onConfigureProvider,
  onAddProvider,
  onManage,
  onManageHarnesses,
  onRetryXai,
  disabled,
  phone = false,
  startTab,
  onTabChange,
}: ModelPanelProps) {
  const accounts = useProviderAccounts()
  const favorites = usePickerFavorites(lists, harness)
  const [query, setQuery] = useState('')
  // T3's rule: open on the favorites when there are any to pick.
  const [chosenTab, setTab] = useState(
    () => startTab ?? (favorites.rows.length > 0 ? FAVORITES_TAB : harness),
  )
  const [olderOpen, setOlderOpen] = useState(false)
  const [activeKey, setActiveKey] = useState<string | null>(null)
  /** The model just picked, until the chat has it. */
  const [picked, setPicked] = useState<ModelRowData | null>(null)
  // What an older model stays in sight for, as it was on opening: a pick or a
  // star that took a row out of the fold would move the rows under the pointer.
  const [startValue, setStartValue] = useState(value)
  // Not there yet while the list loads.
  if (startValue === null && value !== null) setStartValue(value)
  const panelRef = useRef<HTMLDivElement>(null)
  const searchRef = useRef<HTMLInputElement>(null)
  const listRef = useRef<HTMLDivElement>(null)
  const effortRef = useRef<HTMLDivElement>(null)

  const searching = query.trim().length > 0
  const setEffort = (next: ThinkingLevel) => {
    onThinkingLevelChange(next)
    if (value) favorites.rememberEffort(harness, value, next)
  }
  // A harness that left the catalogue meanwhile takes its tab along.
  const tab =
    chosenTab === FAVORITES_TAB ||
    lists.some((entry) => entry.harness.id === chosenTab)
      ? chosenTab
      : harness
  const list = lists.find((entry) => entry.harness.id === tab)
  const own = lists.find((entry) => entry.harness.id === harness)
  const ownLoading = stateOf(harness) === 'loading'
  const configurable = (id: string) => id === harness && !!onConfigureProvider
  const rows: PickerRow[] = automaticRow(automatic, query)
  const listed: PickerRow[] = searching
    ? [
        ...xaiNotice(query, own),
        ...searchRows(
          query,
          lists,
          favorites.opened,
          harness,
          !!onConfigureProvider,
        ),
      ]
    : tab === FAVORITES_TAB
      ? favorites.rows
      : list
        ? harnessRows(list, {
            modelless,
            configurable: configurable(tab),
            olderOpen,
            keep: (id) =>
              (tab === harness && id === startValue) ||
              isFavorite(favorites.opened, tab, id),
          })
        : []
  rows.push(...listed)
  const reasonFor = (row: ModelRowData) =>
    lockedReason ??
    (row.harness.id === harness && ownLoading
      ? 'The models are still loading.'
      : whyNot(row, harness, choice))
  const models = rows.filter((row) => row.kind === 'model')
  const walkable = rows.filter(isWalkable)
  const isSelected = (row: ModelRowData) =>
    row.harness.id === harness && row.option.id === value
  // Without a search only the chat's own model is marked by itself: Enter or
  // Right on another one would move the chat to a model nobody chose.
  const active =
    walkable.find((row) => row.key === activeKey) ??
    (searching
      ? (walkable.find(
          (row) => row.kind !== 'model' || reasonFor(row) === null,
        ) ?? walkable[0])
      : value === null && !unavailable && (automatic || tab === harness)
        ? walkable[0]
        : models.find(isSelected))
  const pickable = models.filter((row) => reasonFor(row) === null)

  // biome-ignore lint/correctness/useExhaustiveDependencies: a tab brings another list, whose active row has to come into view too
  useEffect(() => {
    if (!active) return
    listRef.current
      ?.querySelector(`[data-model-row="${CSS.escape(active.key)}"]`)
      ?.scrollIntoView({ block: 'nearest' })
  }, [active?.key, tab])

  // Once the chat has it and its levels are on screen: straight on to them,
  // or, when it has none, there is nothing left to choose here.
  const arrived = picked !== null && isSelected(picked)
  useEffect(() => {
    if (!arrived) return
    setPicked(null)
    if (!phone && !focusEffortLevel(effortRef.current)) onClose()
  }, [arrived, phone, onClose])

  const pick = (row: ModelRowData) => {
    if (disabled || switching || reasonFor(row) !== null) return
    setActiveKey(row.key)
    // The fold stays as it was for a chat that had no model until now.
    if (startValue === null) setStartValue('')
    if (onPick(row).closes) onClose()
    else setPicked(row)
  }
  const activate = (row: WalkableRow) => {
    if (row.kind === 'older') setOlderOpen(!olderOpen)
    else if (row.kind === 'model') pick(row)
    else if (!disabled && !switching && lockedReason === null)
      automatic?.onSelect()
  }
  /** On by hand: a model still on its way no longer takes the focus along. */
  const walkTo = (key: string | null) => {
    setActiveKey(key)
    setPicked(null)
  }
  const show = (next: string) => {
    setTab(next)
    onTabChange?.(next)
    favorites.release()
    setQuery('')
    walkTo(null)
  }
  const focusSearch = () => searchRef.current?.focus()

  const keys = pickerKeys({
    query,
    rows: walkable,
    active,
    numbered: pickable,
    onMove: walkTo,
    onActivate: activate,
    onType: focusSearch,
    onPickNumber: pick,
    onClear: () => {
      setQuery('')
      setActiveKey(null)
    },
    onLeft: () => {
      const railTab = panelRef.current?.querySelector<HTMLElement>(
        '[data-rail-tab][tabindex="0"]',
      )
      railTab?.focus()
      return railTab != null
    },
    onRight: () => {
      if (!showEffort || phone) return false
      // The column is the chosen model's, so the marked one is chosen first.
      if (active?.kind === 'model' && !isSelected(active)) pick(active)
      else focusEffortLevel(effortRef.current)
      return true
    },
  })

  const effortFixed =
    disabled || switching || ownLoading || lockedReason !== null
  const byHarness = searching || tab === FAVORITES_TAB
  const renderModel = (row: ModelRowData, leading?: ReactNode) => {
    const at = pickable.indexOf(row)
    const id = row.option.id
    return (
      <ModelRow
        key={row.key}
        row={row}
        byHarness={byHarness}
        showProvider={byHarness && fromTwoProviders(row, models)}
        account={accountOf(accounts, providerForModel(id))}
        selected={isSelected(row)}
        active={row.key === active?.key}
        starred={favorites.starred(row.harness.id, id)}
        reason={reasonFor(row)}
        disabled={disabled}
        touch={phone}
        effortLabel={
          row.effort && row.effort !== 'default' && showEffort
            ? effortStopLabel(isSelected(row) ? thinkingLevel : row.effort)
            : undefined
        }
        hint={
          !phone && at >= 0 && at < NUMBERED_ROWS
            ? formatBinding(`Mod+${at + 1}`).join('')
            : undefined
        }
        leading={leading}
        onPick={() => pick(row)}
        onActive={() => setActiveKey(row.key)}
        onStar={() => {
          setActiveKey(row.key)
          favorites.toggle(
            row.harness.id,
            id,
            isSelected(row) ? thinkingLevel : effortOf(row),
            tab === FAVORITES_TAB && !searching,
          )
        }}
      />
    )
  }

  const renderRow = (row: PickerRow): ReactNode => {
    if (row.kind === 'model') return renderModel(row)
    if (row.kind === 'automatic') {
      return (
        <AutomaticRow
          key={row.key}
          row={row}
          selected={value === null && !unavailable}
          active={row.key === active?.key}
          disabled={disabled || lockedReason !== null}
          touch={phone}
          onPick={() => activate(row)}
          onActive={() => setActiveKey(row.key)}
        />
      )
    }
    if (row.kind === 'older') {
      return (
        <OlderRow
          key={row.key}
          row={row}
          active={row.key === active?.key}
          touch={phone}
          onToggle={(byPointer) => {
            setOlderOpen(!olderOpen)
            if (byPointer && !phone) focusSearch()
          }}
          onActive={() => setActiveKey(row.key)}
        />
      )
    }
    const provider = (searching ? own : list)?.providers.find(
      ({ id }) => id === row.group.label,
    )
    return (
      <ProviderRow
        key={row.key}
        row={row}
        provider={provider}
        disabled={disabled || switching}
        onConfigure={onConfigureProvider}
        onRetryXai={onRetryXai}
      />
    )
  }

  /** Another harness that takes no model, or lists none right now. */
  const canPickBare = ({ harness: entry }: HarnessList) =>
    entry.id !== harness &&
    stateOf(entry.id) === 'ready' &&
    !switching &&
    lockedReason === null &&
    choice?.reasonFor(entry) === null
  const note = noteOf(
    searching ? undefined : list,
    models,
    harness,
    lockedReason !== null,
    choice,
  )
  const empty = searching
    ? `No model matches “${query.trim()}”.`
    : list
      ? emptyList(list, stateOf(tab), tab === harness && !!onAddProvider)
      : 'Star a model to keep it here.'

  return (
    // biome-ignore lint/a11y/noStaticElementInteractions: the number keys work from every column inside it
    <div
      ref={panelRef}
      onKeyDown={keys.panel}
      data-model-panel
      className="flex min-h-0 flex-1 flex-col text-sm text-ink"
    >
      <div className={cn('flex min-h-0 flex-1', phone && 'flex-col')}>
        <HarnessRail
          harnesses={lists.map((entry) => entry.harness)}
          selected={searching ? '' : tab}
          onSelect={show}
          reasonFor={(entry) =>
            entry.id === harness ? null : (choice?.reasonFor(entry) ?? null)
          }
          onLeave={focusSearch}
          // A check that ends in a question closes the picker, and with it a
          // provider's half-filled form.
          onAddProvider={onAddProvider}
          addDisabled={disabled || switching}
          horizontal={phone}
        />
        <div className="flex min-h-0 min-w-0 flex-1 flex-col">
          <PickerSearch
            inputRef={searchRef}
            value={query}
            onChange={(next) => {
              setQuery(next)
              walkTo(null)
              favorites.release()
            }}
            onKeyDown={keys.search}
            activeId={active && `model-option-${active.key}`}
            autoFocus={!phone}
          />
          <div
            id="model-picker-list"
            ref={listRef}
            data-model-tab={searching ? 'search' : tab}
            // `relative`: the rows' screen-reader text is absolutely placed, and
            // would otherwise lie outside the list and let the picker itself scroll.
            className="relative flex min-h-0 flex-1 flex-col gap-0.5 overflow-y-auto overscroll-contain p-1.5"
          >
            {rows.slice(0, rows.length - listed.length).map(renderRow)}
            {!searching && (tab === harness || tab === FAVORITES_TAB)
              ? unavailable
              : null}
            {list && !searching && !listed.some(isHeading) ? (
              <h3 className="flex h-8 shrink-0 items-center px-2 text-xs font-medium text-ink-faint">
                {list.harness.name}
              </h3>
            ) : null}
            {(searching ? rows : listed).length === 0 ? (
              <EmptyList
                list={searching ? undefined : list}
                bare={!searching && !!list && canPickBare(list)}
                disabled={disabled}
                onPickHarness={(id) => {
                  onPickHarness?.(id)
                  onClose()
                }}
                onManageHarnesses={onManageHarnesses}
              >
                {empty}
              </EmptyList>
            ) : !searching && tab === FAVORITES_TAB && !phone ? (
              <FavoriteList rows={favorites.rows} onArrange={favorites.arrange}>
                {renderModel}
              </FavoriteList>
            ) : (
              listed.map(renderRow)
            )}
          </div>
          {lockedReason || note ? (
            <PickerNote locked={lockedReason}>{note}</PickerNote>
          ) : null}
          {onManage && !phone ? (
            <div className="flex h-11 shrink-0 items-center border-t border-edge px-1.5">
              <Button
                type="button"
                variant="quiet"
                title="Every model by provider, and your favorites"
                disabled={disabled}
                onClick={onManage}
              >
                <LayoutGrid aria-hidden className="size-4" />
                Manage models
              </Button>
            </div>
          ) : null}
        </div>
        {!showEffort ? null : phone ? (
          <EffortFooter
            options={efforts}
            value={thinkingLevel}
            hasModel={value !== null}
            onChange={setEffort}
            checking={switching}
            disabled={effortFixed}
          >
            {speed}
          </EffortFooter>
        ) : (
          <EffortColumn
            columnRef={effortRef}
            checking={switching}
            options={efforts}
            value={thinkingLevel}
            hasModel={value !== null}
            onChange={setEffort}
            onLeave={focusSearch}
            onDone={onClose}
            disabled={effortFixed}
          >
            {speed}
          </EffortColumn>
        )}
      </div>
    </div>
  )
}
