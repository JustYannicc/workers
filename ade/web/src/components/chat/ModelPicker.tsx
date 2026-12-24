import {
  ArrowLeft,
  ChevronDown,
  Info,
  Lock,
  RefreshCw,
  Zap,
} from '@iii-workers/icons'
import {
  type KeyboardEvent,
  type RefObject,
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
} from 'react'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
} from '@/components/shadcn/dropdown-menu'
import { BottomSheet, BottomSheetContent } from '@/components/ui/BottomSheet'
import { IconButton } from '@/components/ui/IconButton'
import { Pressable } from '@/components/ui/Pressable'
import { useFavoriteModels } from '@/hooks/use-favorite-models'
import { useMediaQuery } from '@/hooks/use-media-query'
import { useModelAccounts } from '@/hooks/use-provider-accounts-value'
import { useConversationsCtxOptional } from '@/lib/conversations-context'
import { DEFAULT_HARNESS_ID } from '@/lib/harnesses'
import { bindingMatchesEvent } from '@/lib/keybindings/bindings'
import type { ProviderListEntry } from '@/lib/models-catalog'
import { NEUTRAL_SURFACE } from '@/lib/neutral-surface'
import { accountOf, ProviderAccountsProvider } from '@/lib/provider-accounts'
import { connectionKindOf } from '@/lib/provider-connection'
import { playUiSound } from '@/lib/ui-sounds'
import { cn } from '@/lib/utils'
import { useUnsavedGuard } from '@/pages/Configuration/tabs/WorkersTab/useUnsavedGuard'
import type {
  ModelId,
  ModelOption,
  SpeedLevel,
  ThinkingLevel,
} from '@/types/chat'
import { AccountDot } from './AccountCard'
import { AddProviderPanel } from './AddProviderPanel'
import { HarnessMark } from './HarnessMark'
import { ModelDetailsPopover } from './ModelDetailsPopover'
import { ConnectionIcon, modelIdentityTitle } from './ModelIdentity'
import { ModelLibraryDialog } from './ModelLibraryDialog'
import { ModelMark } from './ModelMark'
import {
  ConnectedModelPanel,
  type EffortMemory,
} from './model-picker/ConnectedModelPanel'
import { SteadyLabel, steadyAnchor } from './model-picker/steady-anchor'
import type { HarnessChoice } from './model-picker/types'
import type { ModelPickerAutomatic } from './model-picker-catalog'
import {
  formatEffortLabel,
  formatModelLabel,
  formatProviderLabel,
  modelNameFromId,
  providerPresentationFor,
} from './model-picker-presentation'
import { ProviderConfigurationPanel } from './ProviderConfigurationPanel'
import { effortOptionsFor } from './reasoning-efforts'
import {
  effectiveSpeed,
  speedLabel,
  TOGGLE_FAST_BINDING,
  toggledSpeed,
} from './SpeedControl'

// viewport: phone chrome — the sm and md utilities here are the console's
// phone-vs-desktop presentation (touch sizes, 16px text, sheet vs popover),
// not pane layout; see viewport-breakpoint-conformance.test.ts.

const MODEL_PICKER_PAGE_TRANSITION_MS = 250

export interface ModelPickerProps {
  value: ModelId | null
  options: ModelOption[]
  /** The harness `options` belong to; a favorite is starred in one. */
  harness?: string
  /** Every harness, for a picker that chooses one too. */
  choice?: HarnessChoice
  /** Why the model is set for this chat; the picker still opens and says so. */
  lockedReason?: string | null
  /** The same for the moment only (a turn runs): no lock on the trigger. */
  pausedReason?: string | null
  /** A picked model is being checked: nothing else is taken meanwhile. */
  switching?: boolean
  /** Incremented by a parent CTA to open this picker when its trigger is visible. */
  openRequest?: number
  thinkingLevel: ThinkingLevel
  onChange: (next: ModelId, thinkingLevel?: ThinkingLevel) => unknown
  onThinkingLevelChange: (next: ThinkingLevel) => void
  /** The chat's chosen speed; shown only for models that advertise a tier. */
  speed?: SpeedLevel
  /** Absent hides the Speed switch (pickers that configure no sends). */
  onSpeedChange?: (next: SpeedLevel) => void
  disabled?: boolean
  loading?: boolean
  showRefresh?: boolean
  /** Copy shown when models exist but this optional field has no selection. */
  placeholder?: string
  /** Worker/profile pickers can hide provider setup owned by chat settings. */
  showProviderConfiguration?: boolean
  /** Worker/profile pickers can choose a model without configuring effort. */
  showReasoningEffort?: boolean
  /** Providers declared to the router; defaults to the chat context's list. */
  providers?: ProviderListEntry[]
  /**
   * A choice that stores no model (a worker resolves one itself). It leads
   * the list, is selected while `value` is null, and its label is the
   * trigger whenever `value` is null, loading and empty catalogs included.
   */
  automatic?: ModelPickerAutomatic
  className?: string
  /** Styling hook for compact placements such as the chat composer. */
  triggerClassName?: string
  /**
   * `subtle` renders the trigger as quiet text with a disclosure chevron that
   * only gains a background on hover — the chat composer's model label.
   */
  triggerAppearance?: 'default' | 'subtle'
}

interface PickerSubpageHeaderProps {
  title: string
  description: string
  onBack?: () => void
  backButtonRef?: RefObject<HTMLButtonElement | null>
  /** Held while the page waits on something (an add opening its settings). */
  backDisabled?: boolean
}

function PickerSubpageHeader({
  title,
  description,
  onBack,
  backButtonRef,
  backDisabled,
}: PickerSubpageHeaderProps) {
  return (
    <div className="flex shrink-0 items-start gap-2 px-4 py-3 pr-12">
      {onBack ? (
        <IconButton
          ref={backButtonRef}
          label="back to models"
          tooltip="Back to models"
          disabled={backDisabled}
          onClick={onBack}
          className="relative"
        >
          <span
            className="pointer-events-none absolute top-1/2 left-1/2 size-[max(100%,3rem)] -translate-1/2 pointer-fine:hidden"
            aria-hidden="true"
          />
          <ArrowLeft className="size-4 shrink-0" aria-hidden />
        </IconButton>
      ) : null}
      <div className={cn('min-w-0 flex-1', onBack && 'pt-0.5')}>
        <h2 className="font-inter text-lg font-semibold text-ink">{title}</h2>
        <p className="font-inter text-sm text-pretty text-ink-faint">
          {description}
        </p>
      </div>
    </div>
  )
}

/**
 * Room the desktop picker needs above its trigger: the search, a few rows,
 * and the footer. With less above and more below, it
 * opens below instead.
 */
const MENU_MIN_ROOM_ABOVE = 360

export function pickMenuSide(trigger: HTMLElement | null): 'top' | 'bottom' {
  if (!trigger) return 'top'
  const rect = trigger.getBoundingClientRect()
  const below = window.innerHeight - rect.bottom
  return rect.top >= MENU_MIN_ROOM_ABOVE || rect.top >= below ? 'top' : 'bottom'
}

function stopMenuTabPropagation(event: KeyboardEvent<HTMLElement>) {
  if (event.key === 'Tab') event.stopPropagation()
}

/**
 * The dropdown's typeahead claims every printable key that reaches its
 * popup (Base UI calls preventDefault to jump to a matching item) and its
 * list navigation claims the arrows, so a text field inside the picker (the
 * model search, a provider's settings) could not be typed in. Keys pressed
 * in a field stop at the pages; Escape still reaches the menu to close it.
 */
function keepKeysInTextFields(event: KeyboardEvent<HTMLElement>) {
  if (event.key === 'Escape') return
  const target = event.target
  if (
    target instanceof HTMLElement &&
    (target.isContentEditable || target.matches('input, textarea, select'))
  ) {
    event.stopPropagation()
  }
}

type PickerPage = 'models' | 'provider' | 'add-provider'

export function ModelPicker({
  value,
  options,
  harness = DEFAULT_HARNESS_ID,
  choice,
  lockedReason: setReason = null,
  pausedReason = null,
  switching = false,
  openRequest,
  thinkingLevel,
  onChange,
  onThinkingLevelChange,
  speed,
  onSpeedChange,
  disabled,
  loading,
  showRefresh = true,
  placeholder = 'Choose model',
  showProviderConfiguration = true,
  showReasoningEffort = true,
  providers,
  automatic,
  className,
  triggerClassName,
  triggerAppearance = 'default',
}: ModelPickerProps) {
  const lockedReason = setReason ?? pausedReason
  const ctx = useConversationsCtxOptional()
  const presentProviders = providers ?? ctx?.presentProviders ?? []
  const mobileSheet = useMediaQuery('(max-width: 767px)')
  const [open, setOpen] = useState(false)
  const triggerRef = useRef<HTMLButtonElement>(null)
  const consumedOpenRequestRef = useRef(openRequest)
  const [configurationProvider, setConfigurationProvider] = useState<
    string | null
  >(null)
  const [renderedConfigurationProvider, setRenderedConfigurationProvider] =
    useState<string | null>(null)
  const [addProviderOpen, setAddProviderOpen] = useState(false)
  // The library dialog behind Manage models: every model, the favorites.
  const [libraryOpen, setLibraryOpen] = useState(false)
  const [menuSide, setMenuSide] = useState<'top' | 'bottom'>('top')
  // Each opening starts afresh, also one that catches the menu still closing.
  const [visit, setVisit] = useState(0)
  const effortMemory = useRef<EffortMemory>(new Map())
  const [menuAnchor, setMenuAnchor] = useState(() => steadyAnchor(triggerRef))
  // An add on the Add a provider page waiting to open the new provider's
  // settings holds the page's back button meanwhile.
  const [addProviderBusy, setAddProviderBusy] = useState(false)
  const configurationGuard = useUnsavedGuard()
  const favorites = useFavoriteModels(harness, options)
  const providerBackRef = useRef<HTMLButtonElement | null>(null)
  const addProviderBackRef = useRef<HTMLButtonElement | null>(null)
  const configurationOriginRef = useRef<HTMLElement | null>(null)
  const addProviderOriginRef = useRef<HTMLElement | null>(null)
  const returnFocusRef = useRef<HTMLElement | null>(null)

  const optionsById = useMemo(
    () => new Map(options.map((option) => [option.id, option])),
    [options],
  )

  const safeValue =
    value != null && options.some((option) => option.id === value)
      ? value
      : undefined
  const selected = safeValue ? optionsById.get(safeValue) : undefined
  // The harness mark stands for who runs the chat, the model's for the model.
  const runner = choice?.entries.find(({ id }) => id === harness)
  // A harness that chooses its own model has only its name to show.
  const ownsModel = runner !== undefined && !runner.capabilities.model
  // The chat's model while its provider is missing from the catalog (a
  // restart, a dropped connection): the trigger keeps naming it, marked
  // unavailable. Nothing here moves the chat to another model.
  const unavailableValue =
    !loading && !ownsModel && value != null && !safeValue ? value : null
  const accounts = useModelAccounts(presentProviders)
  const selectedEfforts = useMemo(() => effortOptionsFor(selected), [selected])
  const shownSpeed = effectiveSpeed(selected, speed)
  const fastLabel = onSpeedChange ? speedLabel(shownSpeed) : ''
  const handleSpeedChange = onSpeedChange
    ? (next: SpeedLevel) => {
        playUiSound('tick')
        onSpeedChange(next)
      }
    : undefined
  const pickerDisabled = disabled || (loading && !choice)
  const subtle = triggerAppearance === 'subtle'
  const showEffort = selectedEfforts.length > 1 && thinkingLevel !== 'default'
  const effortLabel = formatEffortLabel(thinkingLevel)
  // Who serves it: the worker's own name and mark, so an Anthropic API key
  // and a Claude Code subscription read differently on the same model.
  const shownId = value ?? undefined
  const provider = providerPresentationFor(shownId, presentProviders)
  const providerEntry = presentProviders.find((p) => p.id === provider.id)
  const account = accountOf(accounts, provider.id)
  const connectionKind = connectionKindOf(provider.id, providerEntry, account)
  const automaticShown = automatic !== undefined && value == null
  // Also while its list is still being read, right after a pick in another
  // harness: the name is known, and a label that blinks moves what is beside it.
  const shownName = selected
    ? formatModelLabel(selected.label)
    : value != null && (unavailableValue || loading)
      ? modelNameFromId(value)
      : null
  const identityTitle = shownName
    ? modelIdentityTitle({
        modelLabel: shownName,
        providerLabel: provider.label,
        kind: connectionKind,
        account,
      }) + (unavailableValue ? ' · Unavailable' : '')
    : null
  const triggerLabel = ownsModel
    ? runner.name
    : shownName
      ? shownName
      : automaticShown
        ? automatic.label
        : loading
          ? 'Loading…'
          : options.length > 0
            ? placeholder
            : 'No models'

  // Both ways in place the menu: the trigger, and a request from elsewhere.
  const openMenu = useCallback(() => {
    setMenuSide(pickMenuSide(triggerRef.current))
    setMenuAnchor(steadyAnchor(triggerRef))
    setVisit((count) => count + 1)
    choice?.onOpen()
    setOpen(true)
  }, [choice])

  useEffect(() => {
    if (
      openRequest === undefined ||
      consumedOpenRequestRef.current === openRequest
    ) {
      return
    }
    consumedOpenRequestRef.current = openRequest
    if (pickerDisabled || triggerRef.current?.getClientRects().length === 0) {
      return
    }
    setConfigurationProvider(null)
    setAddProviderOpen(false)
    openMenu()
  }, [openRequest, pickerDisabled, openMenu])

  useEffect(() => {
    if (pickerDisabled && open) setOpen(false)
  }, [pickerDisabled, open])

  useEffect(() => {
    if (configurationProvider !== null) return
    if (renderedConfigurationProvider === null) return
    const timeout = window.setTimeout(
      () => setRenderedConfigurationProvider(null),
      MODEL_PICKER_PAGE_TRANSITION_MS,
    )
    return () => window.clearTimeout(timeout)
  }, [configurationProvider, renderedConfigurationProvider])

  const activePage: PickerPage = configurationProvider
    ? 'provider'
    : addProviderOpen
      ? 'add-provider'
      : 'models'

  useEffect(() => {
    if (activePage === 'provider') {
      const focusBackButton = () => {
        providerBackRef.current?.focus()
      }
      providerBackRef.current?.focus()
      const frame = window.requestAnimationFrame(focusBackButton)
      return () => window.cancelAnimationFrame(frame)
    }
    if (activePage === 'add-provider') {
      const focusBackButton = () => {
        addProviderBackRef.current?.focus()
      }
      addProviderBackRef.current?.focus()
      const frame = window.requestAnimationFrame(focusBackButton)
      return () => window.cancelAnimationFrame(frame)
    }
    const returnFocus = returnFocusRef.current
    if (activePage === 'models' && returnFocus) {
      returnFocusRef.current = null
      returnFocus.focus()
    }
  }, [activePage])

  function rememberActiveElement(): HTMLElement | null {
    return document.activeElement instanceof HTMLElement
      ? document.activeElement
      : null
  }

  function openAddProvider() {
    addProviderOriginRef.current = rememberActiveElement()
    setAddProviderOpen(true)
  }

  function closeAddProvider() {
    returnFocusRef.current = addProviderOriginRef.current
    setAddProviderOpen(false)
  }

  function handleOpenChange(nextOpen: boolean) {
    if (nextOpen) {
      playUiSound('tick')
      openMenu()
      return
    }
    configurationGuard.tryNavigate(() => {
      setOpen(false)
      setConfigurationProvider(null)
      setAddProviderOpen(false)
    })
  }

  function openProviderConfiguration(providerId: string) {
    configurationOriginRef.current = rememberActiveElement()
    setAddProviderOpen(false)
    setRenderedConfigurationProvider(providerId)
    setConfigurationProvider(providerId)
  }

  const sheetHeading =
    activePage === 'models'
      ? 'Model'
      : activePage === 'add-provider'
        ? 'Add a provider'
        : renderedConfigurationProvider
          ? (formatProviderLabel(renderedConfigurationProvider) ??
            renderedConfigurationProvider)
          : 'Provider configuration'

  // The composer's model chip: an info button right beside the model (with
  // the account's dot when the provider has several); a click opens the
  // details (provider, login method, account, status).
  const detailsButton =
    subtle && shownName && provider.id ? (
      <ModelDetailsPopover
        modelId={shownId ?? null}
        modelLabel={shownName}
        providerId={provider.id}
        providerLabel={provider.label}
        provider={providerEntry}
        account={account}
        unavailable={Boolean(unavailableValue)}
        size={account?.multiple && account.color ? 'xs' : 'icon-xs'}
        // Its own hover chip, a hair apart from the model's.
        className="ml-0.5"
      >
        {/* Iconly's Info Circle stands its dot at the foot (a "!"):
            turned over it reads as the "i" of details. */}
        <Info className="size-4 rotate-180" aria-hidden />
        {account?.multiple && account.color ? (
          <AccountDot color={account.color} />
        ) : null}
      </ModelDetailsPopover>
    ) : null

  const pickerTrigger = (
    <Pressable
      ref={triggerRef}
      aria-label={
        loading
          ? 'model (loading catalog)'
          : selected
            ? `model: ${identityTitle}, reasoning effort: ${thinkingLevel}${fastLabel ? `, speed: ${shownSpeed}` : ''}`
            : unavailableValue
              ? `model: ${identityTitle}`
              : automaticShown
                ? `model: ${automatic.label}`
                : 'model'
      }
      aria-description={
        [runner && `Harness: ${runner.name}`, lockedReason]
          .filter(Boolean)
          .join('. ') || undefined
      }
      data-harness-trigger={runner?.id}
      aria-busy={loading || undefined}
      aria-haspopup={mobileSheet ? 'dialog' : 'menu'}
      aria-expanded={open}
      data-state={open ? 'open' : 'closed'}
      disabled={pickerDisabled}
      onClick={mobileSheet ? () => handleOpenChange(!open) : undefined}
      title={
        [
          runner?.name,
          identityTitle ?? (automaticShown ? automatic.label : null),
          lockedReason,
        ]
          .filter(Boolean)
          .join(' · ') || undefined
      }
      className={cn(
        subtle
          ? // Quiet text that reads as part of the composer surface; the
            // hover/open chip is background only, with a disclosure chevron.
            'flex h-10 min-w-0 items-center gap-x-1.5 rounded-md pr-1.5 pl-2 font-inter text-sm text-ink hover:bg-surface-hover focus:outline-none focus-visible:ring-3 focus-visible:ring-ring/50 data-[state=open]:bg-surface-selected sm:h-8'
          : 'flex h-12 min-w-0 flex-1 items-center justify-between gap-x-2 rounded-md px-3 font-inter text-base text-ink hover:bg-surface-hover focus:outline-none focus-visible:ring-3 focus-visible:ring-ring/50 data-[state=open]:bg-surface-selected sm:h-9 sm:text-sm',
        pickerDisabled && 'pointer-events-none opacity-40',
        triggerClassName,
      )}
    >
      {runner ? (
        <HarnessMark harness={runner} />
      ) : shownName ? (
        <ModelMark
          modelId={shownId}
          modelLabel={shownName}
          providerIconSvg={provider.iconSvg}
          providerLabel={provider.label ?? provider.id ?? '?'}
          providerId={provider.id}
        />
      ) : null}
      {setReason ? (
        <Lock aria-hidden className="size-4 shrink-0 text-ink-faint" />
      ) : null}
      <span className="flex min-w-0 flex-1 items-baseline gap-x-1.5 overflow-hidden whitespace-nowrap text-left">
        <span
          className={cn(
            'min-w-0 truncate',
            !shownName && !automaticShown && 'text-ink-faint',
            shownName && subtle && 'font-medium',
          )}
        >
          {triggerLabel}
        </span>
        {/* How the model is paid for (a key, a plan, this machine) and,
            when the provider has several accounts, which one: glyphs, so
            the composer row stays one line; the words are in the title. */}
        {shownName && provider.id && !subtle ? (
          <span
            data-model-connection
            className="flex shrink-0 items-center gap-1 self-center"
          >
            <ConnectionIcon kind={connectionKind} />
            {account?.multiple && account.color ? (
              <AccountDot color={account.color} />
            ) : null}
          </span>
        ) : null}
        {unavailableValue ? (
          <span data-model-unavailable className="shrink-0 text-warn">
            Unavailable
          </span>
        ) : null}
        {selected && showEffort ? (
          <span className="composer-model-effort min-w-0 truncate text-ink-faint">
            {effortLabel}
          </span>
        ) : null}
        {selected && fastLabel ? (
          <span
            data-speed-label
            className="flex shrink-0 items-center gap-0.5 self-center text-ink-faint"
          >
            <Zap className="size-4" aria-hidden />
            {fastLabel}
          </span>
        ) : null}
      </span>
      <ChevronDown
        aria-hidden
        className={cn(
          'size-4 shrink-0 text-ink-faint transition-transform duration-[var(--motion-duration-control)]',
          open && 'rotate-180',
        )}
      />
    </Pressable>
  )

  const modelsPage = (
    <ConnectedModelPanel
      key={visit}
      effortMemory={effortMemory.current}
      phone={mobileSheet}
      value={value}
      unavailableValue={unavailableValue}
      options={options}
      harness={harness}
      choice={choice}
      providers={presentProviders}
      thinkingLevel={thinkingLevel}
      onChange={onChange}
      onThinkingLevelChange={onThinkingLevelChange}
      speed={speed}
      onSpeedChange={onSpeedChange}
      showReasoningEffort={showReasoningEffort}
      lockedReason={lockedReason}
      switching={switching}
      automatic={automatic}
      disabled={disabled}
      loading={loading}
      onConfigureProvider={
        showProviderConfiguration ? openProviderConfiguration : undefined
      }
      onAddProvider={showProviderConfiguration ? openAddProvider : undefined}
      onManage={() => {
        setOpen(false)
        setLibraryOpen(true)
      }}
      onClose={() => setOpen(false)}
    />
  )

  // The three pages stack in one grid cell: the active one is laid out
  // and the others slide away (`iii-ui-motion-picker-page`). Stacking
  // rather than absolute positioning gives each page the picker's whole
  // box, whose height never changes; the subpages mount only when open.
  // ⌘⇧E inside the menu: the Fast row names the chord, and the menu renders
  // outside the chat pane where the composer listens for it.
  const toggleFastInMenu = (event: KeyboardEvent<HTMLDivElement>) => {
    if (
      !handleSpeedChange ||
      lockedReason ||
      switching ||
      !bindingMatchesEvent(TOGGLE_FAST_BINDING, event)
    )
      return false
    const next = toggledSpeed(selected, speed)
    if (!next) return false
    event.preventDefault()
    event.stopPropagation()
    handleSpeedChange(next)
    return true
  }
  const pickerPages = (
    // biome-ignore lint/a11y/noStaticElementInteractions: only shields its text fields' keys from the menu
    <div
      onKeyDown={(event) => {
        if (toggleFastInMenu(event)) return
        if (!mobileSheet) keepKeysInTextFields(event)
      }}
      className="grid min-h-0 flex-1 grid-cols-1 grid-rows-[minmax(0,1fr)] overflow-hidden"
    >
      <div
        data-active={activePage === 'models'}
        aria-hidden={activePage !== 'models'}
        inert={activePage !== 'models'}
        onKeyDown={mobileSheet ? undefined : stopMenuTabPropagation}
        className="iii-ui-motion-picker-page col-start-1 row-start-1 flex min-h-0 flex-col [--picker-page-offset:calc(var(--distance-base)*-1)]"
      >
        {modelsPage}
      </div>

      <div
        data-active={activePage === 'add-provider'}
        aria-hidden={activePage !== 'add-provider'}
        inert={activePage !== 'add-provider'}
        onKeyDown={stopMenuTabPropagation}
        className="iii-ui-motion-picker-page col-start-1 row-start-1 flex min-h-0 flex-col [--picker-page-offset:var(--distance-base)]"
      >
        {addProviderOpen ? (
          <>
            <PickerSubpageHeader
              title="Add a provider"
              description="Provider workers from the workers registry."
              backButtonRef={addProviderBackRef}
              onBack={closeAddProvider}
              backDisabled={addProviderBusy}
            />
            <AddProviderPanel
              disabled={disabled}
              onBusyChange={setAddProviderBusy}
              onConfigureProvider={
                showProviderConfiguration
                  ? openProviderConfiguration
                  : undefined
              }
            />
          </>
        ) : null}
      </div>

      <div
        data-active={activePage === 'provider'}
        aria-hidden={activePage !== 'provider'}
        inert={activePage !== 'provider'}
        onKeyDown={stopMenuTabPropagation}
        className="iii-ui-motion-picker-page col-start-1 row-start-1 flex min-h-0 flex-col [--picker-page-offset:var(--distance-base)]"
      >
        {renderedConfigurationProvider ? (
          <>
            <PickerSubpageHeader
              title={
                formatProviderLabel(renderedConfigurationProvider) ??
                renderedConfigurationProvider
              }
              description="Credentials and provider-specific settings."
              backButtonRef={providerBackRef}
              onBack={() =>
                configurationGuard.tryNavigate(() => {
                  returnFocusRef.current = configurationOriginRef.current
                  setConfigurationProvider(null)
                })
              }
            />
            <ProviderConfigurationPanel
              providerId={renderedConfigurationProvider}
              onDirtyChange={configurationGuard.setDirty}
            />
          </>
        ) : null}
      </div>
    </div>
  )

  return (
    <ProviderAccountsProvider value={accounts}>
      <span className={cn('flex min-w-0 items-center', className)}>
        {mobileSheet ? (
          <>
            {pickerTrigger}
            <BottomSheet open={open} onOpenChange={handleOpenChange}>
              <BottomSheetContent
                heading={sheetHeading}
                headerClassName={
                  activePage === 'models' ? undefined : 'sr-only'
                }
                closeLabel="Close model picker"
                className="h-[min(82dvh,720px)]"
              >
                {pickerPages}
              </BottomSheetContent>
            </BottomSheet>
          </>
        ) : (
          <DropdownMenu open={open} onOpenChange={handleOpenChange}>
            <SteadyLabel
              anchor={menuAnchor}
              label={JSON.stringify([
                runner?.id,
                triggerLabel,
                unavailableValue,
                showEffort && effortLabel,
                fastLabel,
                provider.id,
              ])}
            />
            <DropdownMenuTrigger
              disabled={pickerDisabled}
              render={pickerTrigger}
            />

            <DropdownMenuContent
              anchor={menuAnchor}
              // The side is chosen once, when the picker opens (above the
              // trigger unless there is too little room there, as for a
              // quick-edit card near the top of the editor), and held while it
              // is open: a popup free to flip would jump between above and
              // below when the page around it moves.
              side={menuSide}
              collisionAvoidance={{
                side: 'none',
                align: 'shift',
                fallbackAxisSide: 'none',
              }}
              sideOffset={6}
              // The model chip ends the composer's row: the menu lines up
              // with its right edge and opens over the composer, instead of
              // running past the pane and being shoved against the window.
              align="end"
              collisionPadding={12}
              className={cn(
                NEUTRAL_SURFACE,
                'flex w-[min(560px,calc(100vw-24px))] flex-col overflow-hidden rounded-lg p-0',
                // One height for every page: the lists scroll inside it, so
                // changing the tab, searching or a provider's settings
                // never resizes the box or moves its edge from under the
                // pointer. Never taller than the room beside the trigger.
                'h-[min(70vh,560px,var(--available-height))]',
              )}
            >
              {pickerPages}
            </DropdownMenuContent>
          </DropdownMenu>
        )}

        {detailsButton}

        <ModelLibraryDialog
          open={libraryOpen}
          onOpenChange={setLibraryOpen}
          value={safeValue ?? null}
          options={options}
          providers={presentProviders}
          pinned={favorites.pinned}
          thinkingLevel={thinkingLevel}
          onPinnedChange={favorites.arrange}
          onToggleFavorite={favorites.toggle}
          startsNewChats={harness === DEFAULT_HARNESS_ID}
          disabled={disabled}
        />

        {ctx && showRefresh ? (
          <IconButton
            label="refresh model list"
            tooltip="Refresh model list from providers"
            size="lg"
            disabled={ctx.refreshingModels || disabled}
            onClick={() => {
              void ctx.refreshModels()
            }}
            className="max-sm:size-control-touch"
          >
            <RefreshCw
              className={cn(
                'size-4 shrink-0',
                ctx.refreshingModels && 'animate-spin',
              )}
              aria-hidden
            />
          </IconButton>
        ) : null}
      </span>
    </ProviderAccountsProvider>
  )
}
