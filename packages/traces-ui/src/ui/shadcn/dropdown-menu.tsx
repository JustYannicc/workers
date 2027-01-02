import { CheckIcon, ChevronRightIcon } from '@iii-workers/icons'
import * as Primitive from '@ui-sdk/react/menu'
import { cn } from 'cn'
import * as React from 'react'
import { NEUTRAL_SURFACE } from '../neutral-surface'
import { keepFocus, type StyledPart } from './popup'

function menuState() {
  return {
    controller: Primitive.createMenuController(),
    trigger: null as HTMLButtonElement | null,
    timer: undefined as ReturnType<typeof setTimeout> | undefined,
    hovering: false,
  }
}
const MenuState = React.createContext<ReturnType<typeof menuState> | null>(null)

function DropdownMenu({ onOpenChange, ...props }: Primitive.MenuProps) {
  const [state] = React.useState(menuState)
  React.useEffect(() => () => clearTimeout(state.timer), [state])
  return (
    <MenuState.Provider value={state}>
      <Primitive.Menu
        controller={state.controller}
        onOpenChange={(open, details) => {
          onOpenChange?.(open, details)
          if (!open && !details.canceled) {
            state.hovering = false
            if (props.modal !== false) keepFocus(state, details)
          }
        }}
        {...props}
      />
    </MenuState.Provider>
  )
}

// The top layer already lifts the content above its surroundings.
function DropdownMenuPortal({
  children,
}: {
  children?: React.ReactNode
  keepMounted?: boolean
  container?: Element | null
}) {
  return <>{children}</>
}

function leave(state: ReturnType<typeof menuState> | null) {
  if (!state) return
  clearTimeout(state.timer)
  if (state.hovering)
    state.timer = setTimeout(() => state.controller.close(), 150)
}

function DropdownMenuTrigger({
  openOnHover,
  delay = 100,
  ref,
  ...props
}: React.ComponentProps<typeof Primitive.MenuTrigger> & {
  openOnHover?: boolean
  delay?: number
}) {
  const state = React.useContext(MenuState)
  const keep = React.useCallback(
    (element: HTMLButtonElement | null) => {
      if (state) state.trigger = element
      if (typeof ref === 'function') return ref(element)
      if (ref) ref.current = element
    },
    [state, ref],
  )
  return (
    <Primitive.MenuTrigger
      ref={keep}
      onPointerEnter={(event) => {
        if (!state || !openOnHover || event.pointerType !== 'mouse') return
        clearTimeout(state.timer)
        const anchor = event.currentTarget
        if (anchor.disabled || anchor.getAttribute('aria-expanded') === 'true')
          return
        state.timer = setTimeout(() => {
          state.hovering = true
          void state.controller.open({ anchor, focus: 'none' })
        }, delay)
      }}
      onPointerDown={() => {
        if (state) clearTimeout(state.timer)
      }}
      onPointerLeave={() => leave(state)}
      {...props}
    />
  )
}

function DropdownMenuContent({
  align = 'start',
  side = 'bottom',
  sideOffset = 4,
  className,
  ...props
}: StyledPart<typeof Primitive.MenuContent>) {
  const state = React.useContext(MenuState)
  return (
    <Primitive.MenuContent
      align={align}
      side={side}
      sideOffset={sideOffset}
      onPointerEnter={() => {
        if (state) clearTimeout(state.timer)
      }}
      onPointerLeave={() => leave(state)}
      className={cn(
        NEUTRAL_SURFACE,
        'z-50 max-h-(--available-height) w-auto min-w-32 origin-(--transform-origin) overflow-x-hidden overflow-y-auto rounded-xl bg-popover p-1 font-inter text-popover-foreground shadow-md ring-1 ring-popover-edge duration-100 outline-none data-[side=bottom]:slide-in-from-top-2 data-[side=inline-end]:slide-in-from-left-2 data-[side=inline-start]:slide-in-from-right-2 data-[side=left]:slide-in-from-right-2 data-[side=right]:slide-in-from-left-2 data-[side=top]:slide-in-from-bottom-2 data-open:animate-in data-open:fade-in-0 data-open:zoom-in-95 data-closed:animate-out data-closed:overflow-hidden data-closed:fade-out-0 data-closed:zoom-out-95',
        className,
      )}
      {...props}
    />
  )
}

function DropdownMenuGroup({
  ...props
}: StyledPart<typeof Primitive.MenuGroup>) {
  return <Primitive.MenuGroup data-slot="dropdown-menu-group" {...props} />
}

function DropdownMenuLabel({
  className,
  inset,
  ...props
}: StyledPart<typeof Primitive.MenuGroupLabel> & {
  inset?: boolean
}) {
  return (
    <Primitive.MenuGroupLabel
      data-slot="dropdown-menu-label"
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
  closeOnClick,
  variant = 'default',
  ...props
}: StyledPart<typeof Primitive.MenuItem> & { closeOnClick?: boolean } & {
  inset?: boolean
  variant?: 'default' | 'destructive'
}) {
  return (
    <Primitive.MenuItem
      closeOnSelect={closeOnClick}
      data-slot="dropdown-menu-item"
      data-inset={inset}
      data-variant={variant}
      className={cn(
        "group/dropdown-menu-item relative flex cursor-default items-center gap-1.5 rounded-md px-1.5 py-1 text-sm outline-hidden select-none focus:bg-muted focus:text-foreground not-data-[variant=destructive]:focus:**:text-foreground data-inset:pl-7 data-[variant=destructive]:text-destructive data-[variant=destructive]:focus:bg-destructive/10 data-[variant=destructive]:focus:text-destructive dark:data-[variant=destructive]:focus:bg-destructive/20 data-disabled:pointer-events-none data-disabled:opacity-50 [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*='size-'])]:size-4 data-[variant=destructive]:*:[svg]:text-destructive",
        className,
      )}
      {...props}
    />
  )
}

function DropdownMenuSub({ ...props }: Primitive.MenuSubProps) {
  return <Primitive.MenuSub data-slot="dropdown-menu-sub" {...props} />
}

function DropdownMenuSubTrigger({
  className,
  inset,
  children,
  ...props
}: StyledPart<typeof Primitive.MenuSubTrigger> & {
  inset?: boolean
}) {
  return (
    <Primitive.MenuSubTrigger
      data-slot="dropdown-menu-sub-trigger"
      data-inset={inset}
      className={cn(
        "flex cursor-default items-center gap-1.5 rounded-md px-1.5 py-1 text-sm outline-hidden select-none focus:bg-muted focus:text-foreground not-data-[variant=destructive]:focus:**:text-foreground data-inset:pl-7 data-open:bg-muted data-open:text-foreground [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*='size-'])]:size-4",
        className,
      )}
      {...props}
    >
      {children}
      <ChevronRightIcon className="ml-auto" />
    </Primitive.MenuSubTrigger>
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
      data-slot="dropdown-menu-sub-content"
      className={cn(
        'w-auto min-w-[96px] rounded-lg bg-popover p-1 text-popover-foreground shadow-lg ring-1 ring-popover-edge duration-100 data-[side=bottom]:slide-in-from-top-2 data-[side=left]:slide-in-from-right-2 data-[side=right]:slide-in-from-left-2 data-[side=top]:slide-in-from-bottom-2 data-open:animate-in data-open:fade-in-0 data-open:zoom-in-95 data-closed:animate-out data-closed:fade-out-0 data-closed:zoom-out-95',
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
  value,
  closeOnClick,
  inset,
  indicator,
  ...props
}: Omit<StyledPart<typeof Primitive.MenuCheckboxItem>, 'value'> & {
  value?: string
  closeOnClick?: boolean
} & {
  inset?: boolean
  /** The checked mark; defaults to a check icon. A menu whose "checked"
   *  means something else (hidden, muted) swaps in the glyph that says so. */
  indicator?: React.ReactNode
}) {
  const id = React.useId()
  return (
    <Primitive.MenuCheckboxItem
      value={value ?? id}
      closeOnSelect={closeOnClick}
      data-slot="dropdown-menu-checkbox-item"
      data-inset={inset}
      className={cn(
        "relative flex cursor-default items-center gap-1.5 rounded-md py-1 pr-8 pl-1.5 text-sm outline-hidden select-none focus:bg-muted focus:text-foreground focus:**:text-foreground data-inset:pl-7 data-disabled:pointer-events-none data-disabled:opacity-50 [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*='size-'])]:size-4",
        className,
      )}
      checked={checked}
      {...props}
    >
      <span
        className="pointer-events-none absolute right-2 flex items-center justify-center"
        data-slot="dropdown-menu-checkbox-item-indicator"
      >
        <Primitive.MenuItemIndicator>
          {indicator ?? <CheckIcon />}
        </Primitive.MenuItemIndicator>
      </span>
      {children}
    </Primitive.MenuCheckboxItem>
  )
}

function DropdownMenuRadioGroup({
  ...props
}: StyledPart<typeof Primitive.MenuRadioGroup>) {
  return (
    <Primitive.MenuRadioGroup
      data-slot="dropdown-menu-radio-group"
      {...props}
    />
  )
}

function DropdownMenuRadioItem({
  closeOnClick,
  className,
  children,
  inset,
  ...props
}: StyledPart<typeof Primitive.MenuRadioItem> & { closeOnClick?: boolean } & {
  inset?: boolean
}) {
  return (
    <Primitive.MenuRadioItem
      closeOnSelect={closeOnClick}
      data-slot="dropdown-menu-radio-item"
      data-inset={inset}
      className={cn(
        "relative flex cursor-default items-center gap-1.5 rounded-md py-1 pr-8 pl-1.5 text-sm outline-hidden select-none focus:bg-muted focus:text-foreground focus:**:text-foreground data-inset:pl-7 data-disabled:pointer-events-none data-disabled:opacity-50 [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*='size-'])]:size-4",
        className,
      )}
      {...props}
    >
      <span
        className="pointer-events-none absolute right-2 flex items-center justify-center"
        data-slot="dropdown-menu-radio-item-indicator"
      >
        <Primitive.MenuItemIndicator>
          <CheckIcon />
        </Primitive.MenuItemIndicator>
      </span>
      {children}
    </Primitive.MenuRadioItem>
  )
}

function DropdownMenuSeparator({
  className,
  ...props
}: StyledPart<typeof Primitive.MenuSeparator>) {
  return (
    <Primitive.MenuSeparator
      data-slot="dropdown-menu-separator"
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
  DropdownMenuPortal,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuSeparator,
  DropdownMenuShortcut,
  DropdownMenuSub,
  DropdownMenuSubContent,
  DropdownMenuSubTrigger,
  DropdownMenuTrigger,
}
