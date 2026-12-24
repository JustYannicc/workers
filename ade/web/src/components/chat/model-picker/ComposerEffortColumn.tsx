/**
 * The picker's right column: the model's levels, then its other options.
 *
 * Taken from T3 Code (https://github.com/pingdotgg/t3code, commit 72387102edd),
 * MIT License, Copyright (c) 2026 T3 Tools Inc.; see ade/NOTICE.
 */

import {
  Check as CheckIcon,
  ChevronRight as ChevronRightIcon,
} from '@iii-workers/icons'
import {
  type ComponentProps,
  createContext,
  type KeyboardEvent,
  use,
  useRef,
  useState,
} from 'react'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuTrigger,
} from '@/components/shadcn/dropdown-menu'
import { Switch } from '@/components/shadcn/switch'
import { Pressable } from '@/components/ui/Pressable'
import { cn } from '@/lib/utils'
import {
  type BooleanDescriptor,
  type ColumnControl,
  columnControls,
  type SelectDescriptor,
} from './effort-controls'
import { selectableProviderOptionChoices } from './lib/model-options'
import { RowTooltip } from './RowTooltip'
import {
  getTraitsSectionVisibility,
  type TraitsSelectionInput,
  traitsSelection,
  ULTRATHINK_IN_BODY_NOTE,
} from './traits'

/** What the column needs from its picker: the model it serves. */
export const DockedPickerContext = createContext<{ modelLabel: string }>({
  modelLabel: '',
})

/** The Latin letter of a key on a layout without them (Russian, Greek, Hebrew). */
const latinKey = (event: globalThis.KeyboardEvent) =>
  /^[\p{L}\p{M}]+$/u.test(event.key) && !/\p{Script=Latin}/u.test(event.key)
    ? (event.code.match(/^Key([A-Z])$/)?.[1]?.toLowerCase() ?? event.key)
    : event.key

const COLUMN_ROW =
  'flex h-8 w-full shrink-0 cursor-pointer items-center gap-2 rounded-sm px-2 text-left text-sm text-foreground outline-none hover:bg-surface-hover focus-visible:bg-surface-hover disabled:cursor-not-allowed disabled:opacity-64'
const COLUMN_LABEL =
  'px-2 pt-1.5 pb-1 font-medium text-muted-foreground text-xs'

function ColumnRow(props: {
  label: string
  /** Shown on hover; the column is too narrow to print it under the label. */
  description?: string | undefined
  selected: boolean
  /** The column's one tab stop: the selected level, else the first when none shows as selected. */
  tabStop: boolean
  isDefault?: boolean | undefined
  disabled?: boolean
  onPick: () => void
}) {
  const rowProps = {
    type: 'button',
    role: 'radio',
    'aria-checked': props.selected,
    disabled: props.disabled,
    'data-effort-row': true,
    // Focus lands on a level after a model pick, and a typed letter finds one by its label.
    'data-effort-level': props.label,
    // Up and Down move between rows.
    tabIndex: props.tabStop ? 0 : -1,
    className: COLUMN_ROW,
    onClick: props.onPick,
  } as const
  const content = (
    <>
      <span className="min-w-0 flex-1 truncate">{props.label}</span>
      {props.selected ? (
        <>
          {props.isDefault ? (
            <span className="sr-only">{'Default'}</span>
          ) : null}
          <CheckIcon aria-hidden="true" className="size-3.5" />
        </>
      ) : props.isDefault ? (
        <span className="text-muted-foreground/70 text-xs">{'Default'}</span>
      ) : null}
    </>
  )
  if (!props.description) return <Pressable {...rowProps}>{content}</Pressable>
  return (
    <RowTooltip
      render={<Pressable {...rowProps} />}
      label={props.description}
      side="right"
      wide
    >
      {content}
    </RowTooltip>
  )
}

function moveBetweenRows(event: KeyboardEvent<HTMLElement>) {
  const arrow = event.key === 'ArrowDown' || event.key === 'ArrowUp'
  if (
    !arrow &&
    (event.key.length !== 1 ||
      event.key.trim() === '' ||
      event.ctrlKey ||
      event.altKey ||
      event.metaKey ||
      event.nativeEvent.isComposing)
  )
    return
  // An option's side menu is a React child here, but it moves through its own items.
  if (!event.currentTarget.contains(event.target as Node)) return
  const rows = Array.from(
    event.currentTarget.querySelectorAll<HTMLButtonElement>(
      '[data-effort-row]:not(:disabled)',
    ),
  )
  const focused = event.currentTarget.ownerDocument.activeElement
  const index = rows.findIndex((row) => row === focused)
  const nextLevel = (key: string) =>
    [...rows.slice(index + 1), ...rows.slice(0, index + 1)].find((row) =>
      row.dataset.effortLevel?.toLowerCase().startsWith(key.toLowerCase()),
    )
  // The typed letter goes first, so a translated level is found by its own first letter.
  const next = arrow
    ? rows[
        Math.min(
          rows.length - 1,
          Math.max(0, index + (event.key === 'ArrowDown' ? 1 : -1)),
        )
      ]
    : (nextLevel(event.key) ?? nextLevel(latinKey(event.nativeEvent)))
  if (!next) return
  event.preventDefault()
  event.stopPropagation()
  next.focus()
  next.scrollIntoView({ block: 'nearest' })
}

function EffortLevels(props: { traits: TraitsSelectionInput }) {
  const traits = traitsSelection(props.traits)
  const { effort, others } = columnControls(
    traits.selectDescriptors,
    traits.booleanDescriptors,
  )
  if (traits.modelIsUnavailable) {
    return (
      <>
        {traits.descriptors.map((descriptor) => {
          const value = traits.currentLabel(descriptor)
          return value ? (
            <div key={descriptor.id}>
              <div className={COLUMN_LABEL}>{descriptor.label}</div>
              <div className="px-2 pb-1.5 text-muted-foreground/80 text-xs">
                {value}
              </div>
            </div>
          ) : null
        })}
      </>
    )
  }
  if (!effort && others.length === 0) return <NoEffortRow />
  // Ultrathink in the prompt locks the levels; the first option then holds the tab stop.
  const locked =
    effort?.descriptor.id === traits.primarySelectDescriptor?.id &&
    traits.ultrathinkInBodyText
  return (
    <>
      {effort ? (
        <EffortRows control={effort} traits={traits} locked={locked} />
      ) : null}
      {others.length > 0 ? (
        <div
          className={cn(
            'flex flex-col gap-0.5',
            effort && 'mt-1 border-t border-border/70 pt-1',
          )}
        >
          {others.map((control, index) =>
            control.kind === 'boolean' ? (
              <OptionSwitchRow
                key={control.descriptor.id}
                descriptor={control.descriptor}
                traits={traits}
                tabStop={(!effort || locked) && index === 0}
              />
            ) : (
              <OptionMenuRow
                key={control.descriptor.id}
                descriptor={control.descriptor}
                traits={traits}
                tabStop={(!effort || locked) && index === 0}
              />
            ),
          )}
        </div>
      ) : null}
    </>
  )
}

type TraitsSelection = ReturnType<typeof traitsSelection>

function EffortRows(props: {
  control: ColumnControl
  traits: TraitsSelection
  locked: boolean
}) {
  const { control, traits } = props
  const { descriptor } = control
  if (control.kind === 'boolean') {
    return (
      <div
        role="radiogroup"
        aria-label={descriptor.label}
        className="flex flex-col gap-0.5"
      >
        {([true, false] as const).map((value) => (
          <ColumnRow
            key={String(value)}
            label={value ? 'On' : 'Off'}
            selected={(control.descriptor.currentValue === true) === value}
            tabStop={(control.descriptor.currentValue === true) === value}
            onPick={() => traits.changeBoolean(descriptor.id, value)}
          />
        ))}
      </div>
    )
  }
  const { locked } = props
  const value = traits.selectValue(control.descriptor)
  const choices = selectableProviderOptionChoices(control.descriptor)
  // An "Ultrathink:" prefix selects a level the column does not offer.
  const shown = choices.some((option) => option.id === value)
  return (
    <div
      role="radiogroup"
      aria-label={descriptor.label}
      className="flex flex-col gap-0.5"
    >
      {locked ? (
        <div className="px-2 pb-1.5 text-muted-foreground/80 text-xs">
          {ULTRATHINK_IN_BODY_NOTE}
        </div>
      ) : null}
      {choices.map((option, index) => (
        <ColumnRow
          key={option.id}
          label={option.label}
          selected={option.id === value}
          tabStop={shown ? option.id === value : index === 0}
          description={option.description}
          // One that is called so needs no second word for it.
          isDefault={option.isDefault && !option.label.startsWith('Default')}
          disabled={locked}
          onPick={() => traits.changeSelect(control.descriptor, option.id)}
        />
      ))}
    </div>
  )
}

const OPTION_ROW = cn(COLUMN_ROW, 'h-auto py-1')

function OptionRow(props: ComponentProps<typeof Pressable>) {
  return (
    <Pressable
      {...props}
      className={cn(OPTION_ROW, 'data-popup-open:bg-surface-hover')}
    />
  )
}

/** An option's name over its current value. */
function OptionRowText(props: { label: string; value: string }) {
  return (
    <span className="flex min-w-0 flex-1 flex-col">
      <span className="truncate text-muted-foreground text-xs">
        {props.label}
      </span>
      <span className="truncate">{props.value}</span>
    </span>
  )
}

/**
 * One select besides reasoning, such as an agent's session mode. It names the current choice and
 * opens the rest beside the column, so any number of options leaves the levels in place.
 */
function OptionMenuRow(props: {
  descriptor: SelectDescriptor
  traits: TraitsSelection
  /** Holds the column's tab stop when the model has no levels. */
  tabStop: boolean
}) {
  const { descriptor, traits } = props
  const [open, setOpen] = useState(false)
  const triggerRef = useRef<HTMLButtonElement>(null)
  const popupRef = useRef<HTMLDivElement>(null)
  const choices = selectableProviderOptionChoices(descriptor)
  const value = traits.selectValue(descriptor)
  const current = choices.find((choice) => choice.id === value)?.label ?? ''
  return (
    <DropdownMenu
      open={open}
      // A modal menu would cover the picker, so the next click there would only close it.
      modal={false}
      onOpenChange={setOpen}
      onOpenChangeComplete={(isOpen) => {
        if (!isOpen) return
        const checked = popupRef.current?.querySelector<HTMLElement>(
          '[role="menuitemradio"][aria-checked="true"]',
        )
        checked?.focus({ preventScroll: true })
        checked?.scrollIntoView({ block: 'nearest' })
      }}
    >
      {/* No hover opening: an opened menu takes focus, which would steal typing from search. */}
      <DropdownMenuTrigger
        render={
          <OptionRow
            ref={triggerRef}
            data-effort-row
            tabIndex={props.tabStop ? 0 : -1}
            aria-label={`${descriptor.label}: ${current}`}
            onKeyDown={(event) => {
              if (event.key !== 'ArrowRight') return
              event.preventDefault()
              event.stopPropagation()
              setOpen(true)
            }}
          />
        }
      >
        <OptionRowText label={descriptor.label} value={current} />
        <ChevronRightIcon
          aria-hidden="true"
          className="-me-1 size-3.5 shrink-0 text-muted-foreground"
        />
      </DropdownMenuTrigger>
      <DropdownMenuContent
        ref={popupRef}
        side="right"
        align="start"
        sideOffset={6}
        // A full-width column on phones leaves no room beside it, so fall below or above.
        collisionAvoidance={{ fallbackAxisSide: 'end' }}
        className="max-w-72"
        data-model-picker-option-menu
        onBlur={(event) => {
          // Base UI skips focus-out dismissal when a shortcut moves focus programmatically.
          // Check the positioner, not the popup, so Tab through its focus guards still works.
          const container =
            event.currentTarget.parentElement ?? event.currentTarget
          if (
            event.relatedTarget instanceof Node &&
            !container.contains(event.relatedTarget) &&
            !triggerRef.current?.contains(event.relatedTarget)
          ) {
            setOpen(false)
          }
        }}
        onKeyDown={(event) => {
          if (event.key !== 'ArrowLeft') return
          event.preventDefault()
          event.stopPropagation()
          setOpen(false)
        }}
      >
        <DropdownMenuRadioGroup
          aria-label={descriptor.label}
          value={value}
          onValueChange={(next: string) => {
            if (next !== value) traits.changeSelect(descriptor, next)
          }}
        >
          {choices.map((choice) => (
            <DropdownMenuRadioItem
              key={choice.id}
              value={choice.id}
              closeOnClick
            >
              <span className="flex items-center gap-3">
                <span className="flex min-w-0 flex-1 flex-col">
                  <span dir="auto" className="truncate">
                    {choice.label}
                  </span>
                  {choice.description ? (
                    <span
                      dir="auto"
                      className="line-clamp-2 text-muted-foreground text-xs"
                    >
                      {choice.description}
                    </span>
                  ) : null}
                </span>
                {choice.isDefault ? (
                  <span className="text-muted-foreground/70 text-xs">
                    {'Default'}
                  </span>
                ) : null}
              </span>
            </DropdownMenuRadioItem>
          ))}
        </DropdownMenuRadioGroup>
      </DropdownMenuContent>
    </DropdownMenu>
  )
}

/** A two-state option toggles in place; a menu would add a click for nothing. */
function OptionSwitchRow(props: {
  descriptor: BooleanDescriptor
  traits: TraitsSelection
  tabStop: boolean
}) {
  const { descriptor, traits } = props
  const checked = descriptor.currentValue === true
  return (
    // biome-ignore lint/a11y/noLabelWithoutControl: the switch inside is its control
    <label className={cn(OPTION_ROW, 'has-focus-visible:bg-surface-hover')}>
      <OptionRowText label={descriptor.label} value={checked ? 'On' : 'Off'} />
      <Switch
        checked={checked}
        onCheckedChange={(next) => traits.changeBoolean(descriptor.id, next)}
        aria-label={descriptor.label}
        data-effort-row
        tabIndex={props.tabStop ? 0 : -1}
      />
    </label>
  )
}

function NoEffortRow() {
  return (
    <div className="flex h-8 items-center px-2 text-muted-foreground text-sm">
      No effort levels
    </div>
  )
}

/** The model picker's effort column: the selected model's levels and its other options. */
export function ComposerEffortColumn(props: {
  traits: TraitsSelectionInput | null
}) {
  const picker = use(DockedPickerContext)
  const visibility = props.traits
    ? getTraitsSectionVisibility(props.traits)
    : null
  const controls =
    props.traits && visibility
      ? columnControls(
          visibility.selectDescriptors,
          visibility.booleanDescriptors,
        )
      : null
  return (
    <>
      {/* Matches the search row's box, so one rule runs across the top of the popup. */}
      <div className="shrink-0 px-3 pt-2.5">
        <div className="flex h-8.25 -translate-y-px items-center gap-2 border-b border-border/70 pb-1.5 text-sm">
          <span
            dir="auto"
            className="max-w-2/3 shrink-0 truncate text-muted-foreground"
          >
            {controls?.effort?.descriptor.label ??
              (controls?.others.length ? 'Options' : 'Effort')}
          </span>
          {visibility?.modelIsUnavailable ? null : (
            <span className="ms-auto min-w-0 truncate text-muted-foreground">
              {picker.modelLabel}
            </span>
          )}
        </div>
      </div>
      {/* pt-2.5 puts the first level on the same line as the first model. */}
      <div
        className="flex min-h-0 flex-1 flex-col gap-0.5 overflow-y-auto overscroll-contain px-2 pt-2.5 pb-1.5"
        // Capture, so Up and Down on an option row move rows instead of opening its menu.
        onKeyDownCapture={moveBetweenRows}
      >
        {props.traits ? (
          <EffortLevels traits={props.traits} />
        ) : (
          <NoEffortRow />
        )}
      </div>
    </>
  )
}
