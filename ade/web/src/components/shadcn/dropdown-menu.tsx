import { CheckIcon, ChevronRightIcon } from '@iii-workers/icons'
import * as MenuPrimitive from '@ui-sdk/react/menu'
import * as React from 'react'
import { NEUTRAL_SURFACE } from '@/lib/neutral-surface'
import { popupContainer, useExtensionScope, useInPopup } from '@/lib/ui-scope'
import { cn } from '@/lib/utils'

/** An element's ref, or a function, or `false` to leave the focus where it is. */
type FinalFocus =
  | React.RefObject<HTMLElement | null>
  | MenuPrimitive.MenuFinalFocus
  | boolean

function focusTarget(target: FinalFocus | undefined) {
  if (target === undefined || target === true) return undefined
  if (target === false) return 'none'
  return typeof target === 'object' && 'current' in target
    ? () => target.current
    : target
}

type StringClass<Props> = Omit<Props, 'className'> & { className?: string }

/** Whether choosing the row closes the menu. */
type CloseOnClick = { closeOnClick?: boolean }

type Close = Parameters<NonNullable<MenuPrimitive.MenuProps['onOpenChange']>>[1]

/** Where the focus goes back to; the trigger and the content fill it in. */
const FocusBack = React.createContext<{
  trigger: HTMLElement | null
  finalFocus: FinalFocus | undefined
}>({ trigger: null, finalFocus: undefined })

/**
 * An open menu takes the press beside it, so the button or field under that
 * press never gets the focus. UI SDK leaves the focus to it all the same, and
 * then nothing has it.
 */
function keepFocus(
  { trigger, finalFocus }: React.ContextType<typeof FocusBack>,
  { event, reason }: Close,
) {
  if (reason !== 'outside-press' || finalFocus === false) return
  const look = () =>
    setTimeout(() => {
      const active = document.activeElement
      const lost =
        !active ||
        active === document.body ||
        active.closest('[data-slot="menu-content"][data-closed]')
      if (!lost) return
      const given =
        typeof finalFocus === 'object' && 'current' in finalFocus
          ? finalFocus.current
          : null
      ;(given ?? trigger)?.focus({ preventScroll: true })
    })
  // The browser moves the focus between the press and its end.
  if (event?.type !== 'pointerdown') look()
  else window.addEventListener('pointerup', look, { once: true, capture: true })
}

function DropdownMenu({ onOpenChange, ...props }: MenuPrimitive.MenuProps) {
  const [back] = React.useState<React.ContextType<typeof FocusBack>>(() => ({
    trigger: null,
    finalFocus: undefined,
  }))
  return (
    <FocusBack.Provider value={back}>
      <MenuPrimitive.Menu
        onOpenChange={(open, details) => {
          onOpenChange?.(open, details)
          if (!open && !details.canceled && props.modal !== false)
            keepFocus(back, details)
        }}
        {...props}
      />
    </FocusBack.Provider>
  )
}

function DropdownMenuTrigger({
  nativeButton: _nativeButton,
  ref,
  ...props
}: React.ComponentProps<typeof MenuPrimitive.MenuTrigger> & {
  /** Not needed: the trigger is whatever `render` draws. */
  nativeButton?: boolean
}) {
  const back = React.useContext(FocusBack)
  const keep = React.useCallback(
    (element: HTMLButtonElement | null) => {
      back.trigger = element
      if (typeof ref === 'function') return ref(element)
      if (ref) ref.current = element
    },
    [back, ref],
  )
  return <MenuPrimitive.MenuTrigger ref={keep} {...props} />
}

function DropdownMenuContent({
  anchor,
  align = 'start',
  alignOffset = 0,
  side = 'bottom',
  sideOffset = 4,
  collisionPadding = 10,
  collisionAvoidance: _collisionAvoidance,
  finalFocus,
  className,
  ...props
}: StringClass<
  Omit<React.ComponentProps<typeof MenuPrimitive.MenuContent>, 'finalFocus'>
> & {
  finalFocus?: FinalFocus
  /** UI SDK finds the side with room by itself and has no say in it. */
  collisionAvoidance?: unknown
}) {
  // A worker's menu stays under its `[data-iii-ui]` CSS scope. In a dialog it is
  // drawn where it stands: a dialog hides everything beside itself.
  const outside = popupContainer(useExtensionScope())
  const container = useInPopup() ? undefined : outside
  const back = React.useContext(FocusBack)
  React.useLayoutEffect(() => {
    back.finalFocus = finalFocus
  }, [back, finalFocus])
  return (
    <MenuPrimitive.MenuContent
      anchor={anchor}
      align={align}
      alignOffset={alignOffset}
      side={side}
      sideOffset={sideOffset}
      collisionPadding={collisionPadding}
      container={container}
      finalFocus={focusTarget(finalFocus)}
      className={cn(
        NEUTRAL_SURFACE,
        'z-50 max-h-(--available-height) w-auto min-w-44 origin-(--transform-origin) overflow-x-hidden overflow-y-auto overscroll-contain rounded-lg bg-popover p-1.5 font-inter text-popover-foreground shadow-floating ring-1 ring-popover-edge duration-100 outline-none data-[side=bottom]:slide-in-from-top-2 data-[side=inline-end]:slide-in-from-left-2 data-[side=inline-start]:slide-in-from-right-2 data-[side=left]:slide-in-from-right-2 data-[side=right]:slide-in-from-left-2 data-[side=top]:slide-in-from-bottom-2 data-open:animate-in data-open:fade-in-0 data-open:zoom-in-95 data-closed:animate-out data-closed:overflow-hidden data-closed:fade-out-0 data-closed:zoom-out-95',
        className,
      )}
      {...props}
    />
  )
}

function DropdownMenuGroup({
  ...props
}: React.ComponentProps<typeof MenuPrimitive.MenuGroup>) {
  return <MenuPrimitive.MenuGroup {...props} />
}

function DropdownMenuLabel({
  className,
  inset,
  ...props
}: StringClass<React.ComponentProps<typeof MenuPrimitive.MenuGroupLabel>> & {
  inset?: boolean
}) {
  return (
    <MenuPrimitive.MenuGroupLabel
      data-inset={inset}
      className={cn(
        'px-1.5 py-1 text-xs font-medium text-muted-foreground data-inset:pl-7',
        className,
      )}
      {...props}
    />
  )
}

function DropdownMenuItem({
  className,
  inset,
  variant = 'default',
  closeOnClick,
  onSelect: _onSelect,
  ...props
}: StringClass<
  Omit<React.ComponentProps<typeof MenuPrimitive.MenuItem>, 'onSelect'>
> &
  CloseOnClick & {
    inset?: boolean
    variant?: 'default' | 'destructive'
    /** Text being selected, as on any element; choosing the row is `onClick`. */
    onSelect?: React.ReactEventHandler<HTMLDivElement>
  }) {
  return (
    <MenuPrimitive.MenuItem
      data-inset={inset}
      data-variant={variant}
      closeOnSelect={closeOnClick}
      className={cn(
        "group/dropdown-menu-item relative flex cursor-default items-center gap-1.5 rounded-sm px-1.5 py-1 text-sm outline-hidden select-none focus:bg-surface-hover focus:text-foreground not-data-[variant=destructive]:focus:**:text-foreground data-inset:pl-7 data-[variant=destructive]:text-destructive data-[variant=destructive]:focus:bg-destructive/10 data-[variant=destructive]:focus:text-destructive dark:data-[variant=destructive]:focus:bg-destructive/20 data-disabled:pointer-events-none data-disabled:opacity-50 [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*='size-'])]:size-4 data-[variant=destructive]:*:[svg]:text-destructive",
        className,
      )}
      {...props}
    />
  )
}

function DropdownMenuSub({ ...props }: MenuPrimitive.MenuSubProps) {
  // A submenu's content has a place of its own, or it would overwrite the menu's.
  const [own] = React.useState<React.ContextType<typeof FocusBack>>(() => ({
    trigger: null,
    finalFocus: undefined,
  }))
  return (
    <FocusBack.Provider value={own}>
      <MenuPrimitive.MenuSub {...props} />
    </FocusBack.Provider>
  )
}

function DropdownMenuSubTrigger({
  className,
  inset,
  children,
  ...props
}: StringClass<React.ComponentProps<typeof MenuPrimitive.MenuSubTrigger>> & {
  inset?: boolean
  children?: React.ReactNode
}) {
  return (
    <MenuPrimitive.MenuSubTrigger
      data-inset={inset}
      className={cn(
        "flex cursor-default items-center gap-1.5 rounded-sm px-1.5 py-1 text-sm outline-hidden select-none focus:bg-surface-hover focus:text-foreground not-data-[variant=destructive]:focus:**:text-foreground data-inset:pl-7 data-open:bg-surface-selected data-open:text-foreground [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*='size-'])]:size-4",
        className,
      )}
      {...props}
    >
      {children}
      <ChevronRightIcon className="ml-auto" />
    </MenuPrimitive.MenuSubTrigger>
  )
}

function DropdownMenuSubContent({
  align = 'start',
  alignOffset = -3,
  side = 'right',
  sideOffset = 0,
  className,
  ...props
}: React.ComponentProps<typeof DropdownMenuContent>) {
  return (
    <DropdownMenuContent
      className={cn(
        'w-auto min-w-[96px] rounded-lg bg-popover p-1.5 text-popover-foreground shadow-floating ring-1 ring-popover-edge duration-100 data-[side=bottom]:slide-in-from-top-2 data-[side=left]:slide-in-from-right-2 data-[side=right]:slide-in-from-left-2 data-[side=top]:slide-in-from-bottom-2 data-open:animate-in data-open:fade-in-0 data-open:zoom-in-95 data-closed:animate-out data-closed:fade-out-0 data-closed:zoom-out-95',
        className,
      )}
      align={align}
      alignOffset={alignOffset}
      side={side}
      sideOffset={sideOffset}
      {...props}
    />
  )
}

function DropdownMenuCheckboxItem({
  className,
  children,
  checked,
  inset,
  indicator,
  value,
  closeOnClick,
  ...props
}: StringClass<
  Omit<
    React.ComponentProps<typeof MenuPrimitive.MenuCheckboxItem>,
    'value' | 'children'
  >
> &
  CloseOnClick & {
    children?: React.ReactNode
    /** What the menu calls the row; only needed to tell rows apart in its data. */
    value?: string
    inset?: boolean
    /** The checked mark; defaults to a check icon. A menu whose "checked"
     *  means something else (hidden, muted) swaps in the glyph that says so. */
    indicator?: React.ReactNode
  }) {
  const id = React.useId()
  return (
    <MenuPrimitive.MenuCheckboxItem
      data-inset={inset}
      value={value ?? id}
      closeOnSelect={closeOnClick}
      className={cn(
        "relative flex cursor-default items-center gap-1.5 rounded-sm py-1 pr-8 pl-1.5 text-sm outline-hidden select-none focus:bg-surface-hover focus:text-foreground focus:**:text-foreground data-inset:pl-7 data-disabled:pointer-events-none data-disabled:opacity-50 [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*='size-'])]:size-4",
        className,
      )}
      checked={checked}
      {...props}
    >
      <span
        className="pointer-events-none absolute right-2 flex items-center justify-center"
        data-slot="dropdown-menu-checkbox-item-indicator"
      >
        <MenuPrimitive.MenuItemIndicator>
          {indicator ?? <CheckIcon />}
        </MenuPrimitive.MenuItemIndicator>
      </span>
      {children}
    </MenuPrimitive.MenuCheckboxItem>
  )
}

/* A group's values may be anything; UI SDK's are text. The group knows which
   text stands for which value. */
const textOf = (value: unknown) =>
  typeof value === 'string' ? value : `${typeof value} ${String(value)}`

const RadioValues = React.createContext<{
  know: (value: unknown) => () => void
  /** The group is asked for the value it has already: a choice, too. UI SDK's
   *  own says nothing then. */
  repick: (value: unknown) => void
}>({ know: () => () => {}, repick: () => {} })

// biome-ignore lint/suspicious/noExplicitAny: a group's values are its caller's own
type Value = any

function DropdownMenuRadioGroup({
  value,
  defaultValue,
  onValueChange,
  ...props
}: Omit<
  React.ComponentProps<typeof MenuPrimitive.MenuRadioGroup>,
  'value' | 'onValueChange' | 'defaultValue'
> & {
  value?: Value
  defaultValue?: Value
  onValueChange?: (value: Value) => void
}) {
  const values = React.useRef(new Map<string, unknown>())
  const latest = React.useRef({ value, onValueChange })
  latest.current = { value, onValueChange }
  const [context] = React.useState(() => ({
    know(known: unknown) {
      values.current.set(textOf(known), known)
      return () => void values.current.delete(textOf(known))
    },
    repick(picked: unknown) {
      if (picked === latest.current.value)
        latest.current.onValueChange?.(picked)
    },
  }))
  const text = (given: unknown) =>
    given === undefined ? undefined : textOf(given)
  return (
    <RadioValues.Provider value={context}>
      <MenuPrimitive.MenuRadioGroup
        value={text(value)}
        defaultValue={text(defaultValue)}
        onValueChange={(next: string) =>
          onValueChange?.(
            values.current.has(next) ? values.current.get(next) : next,
          )
        }
        {...props}
      />
    </RadioValues.Provider>
  )
}

function DropdownMenuRadioItem({
  className,
  children,
  inset,
  closeOnClick,
  disabled,
  onClick,
  value,
  ...props
}: StringClass<
  Omit<
    React.ComponentProps<typeof MenuPrimitive.MenuRadioItem>,
    'children' | 'value'
  >
> &
  CloseOnClick & {
    children?: React.ReactNode
    value: Value
    inset?: boolean
  }) {
  const { know, repick } = React.useContext(RadioValues)
  React.useLayoutEffect(() => know(value), [know, value])
  return (
    <MenuPrimitive.MenuRadioItem
      data-inset={inset}
      closeOnSelect={closeOnClick}
      disabled={disabled}
      value={textOf(value)}
      onClick={(event) => {
        onClick?.(event)
        if (!disabled && !event.defaultPrevented) repick(value)
      }}
      className={cn(
        "relative flex cursor-default items-center gap-1.5 rounded-sm py-1 pr-8 pl-1.5 text-sm outline-hidden select-none focus:bg-surface-hover focus:text-foreground focus:**:text-foreground data-inset:pl-7 data-disabled:pointer-events-none data-disabled:opacity-50 [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*='size-'])]:size-4",
        className,
      )}
      {...props}
    >
      <span
        className="pointer-events-none absolute right-2 flex items-center justify-center"
        data-slot="dropdown-menu-radio-item-indicator"
      >
        <MenuPrimitive.MenuItemIndicator>
          <CheckIcon />
        </MenuPrimitive.MenuItemIndicator>
      </span>
      {children}
    </MenuPrimitive.MenuRadioItem>
  )
}

function DropdownMenuSeparator({
  className,
  ...props
}: StringClass<React.ComponentProps<typeof MenuPrimitive.MenuSeparator>>) {
  return (
    <MenuPrimitive.MenuSeparator
      className={cn('-mx-1 my-1 h-px bg-border', className)}
      {...props}
    />
  )
}

function DropdownMenuShortcut({
  className,
  ...props
}: React.ComponentProps<'span'>) {
  return (
    <span
      data-slot="dropdown-menu-shortcut"
      className={cn(
        'ml-auto text-xs tracking-widest text-muted-foreground group-focus/dropdown-menu-item:text-foreground',
        className,
      )}
      {...props}
    />
  )
}

export {
  DropdownMenu,
  DropdownMenuCheckboxItem,
  DropdownMenuContent,
  DropdownMenuGroup,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuSeparator,
  DropdownMenuShortcut,
  DropdownMenuSub,
  DropdownMenuSubContent,
  DropdownMenuSubTrigger,
  DropdownMenuTrigger,
}
