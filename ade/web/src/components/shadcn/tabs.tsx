'use client'

import { type RenderProp, renderElement } from '@ui-sdk/react/primitive'
import {
  TabsList as List,
  TabsPanel,
  Tabs as TabsRoot,
  TabsTab,
} from '@ui-sdk/react/tabs'
import { cva, type VariantProps } from 'class-variance-authority'
import * as React from 'react'
import { axisAttributes, choiceKeys, controlRender } from '@/lib/control'
import type { StyledPart } from '@/lib/popup'
import { cn } from '@/lib/utils'

type Navigation = { activateOnFocus: boolean; loopFocus: boolean }
const defaults = { activateOnFocus: false, loopFocus: true }
const TabContext = React.createContext<{
  keys: ReturnType<typeof choiceKeys>
  configure: (options: Navigation) => void
} | null>(null)

function useTabs() {
  const context = React.useContext(TabContext)
  if (!context) throw new Error('A tab needs a Tabs root')
  return context
}

type RootProps = StyledPart<typeof TabsRoot>
type TabsProps<T> = Omit<
  RootProps,
  'value' | 'defaultValue' | 'onValueChange'
> & {
  value?: T | null
  defaultValue?: T | null
  onValueChange?(
    next: T | null,
    details: Parameters<NonNullable<RootProps['onValueChange']>>[1],
  ): void
}

function Tabs<T>({
  className,
  orientation = 'horizontal',
  value,
  defaultValue,
  onValueChange,
  ...props
}: TabsProps<T>) {
  const [nav, configure] = React.useState(defaults)
  const [context] = React.useState(() => ({ keys: choiceKeys(), configure }))
  const { keys } = context
  return (
    <TabContext.Provider value={context}>
      <TabsRoot
        orientation={orientation}
        {...axisAttributes(orientation)}
        activation={nav.activateOnFocus ? 'automatic' : 'manual'}
        loop={nav.loopFocus}
        value={keys.optional(value)}
        defaultValue={keys.optional(defaultValue)}
        onValueChange={(key, details) =>
          onValueChange?.(
            key === null ? null : (keys.decode(key) as T),
            details,
          )
        }
        className={cn(
          'group/tabs flex gap-2 data-horizontal:flex-col',
          className,
        )}
        {...props}
      />
    </TabContext.Provider>
  )
}

const tabsListVariants = cva(
  'group/tabs-list inline-flex w-fit items-center justify-center rounded-lg p-[3px] text-muted-foreground group-data-horizontal/tabs:h-8 group-data-vertical/tabs:h-fit group-data-vertical/tabs:flex-col data-[variant=line]:rounded-none',
  {
    variants: {
      variant: {
        default: 'bg-muted inset-shadow-2xs',
        line: 'gap-1 bg-transparent',
      },
    },
    defaultVariants: {
      variant: 'default',
    },
  },
)

function TabsList({
  className,
  variant = 'default',
  activateOnFocus = false,
  loopFocus = true,
  render,
  ...props
}: StyledPart<typeof List> &
  Partial<Navigation> &
  VariantProps<typeof tabsListVariants>) {
  const { configure } = useTabs()
  React.useLayoutEffect(() => {
    if (!activateOnFocus && loopFocus) return
    configure({ activateOnFocus, loopFocus })
    return () => configure(defaults)
  }, [activateOnFocus, loopFocus, configure])
  return (
    <List
      render={controlRender('div', 'tabs-list', render)}
      data-variant={variant}
      className={cn(tabsListVariants({ variant }), className)}
      {...props}
    />
  )
}

type TabProps = Omit<StyledPart<typeof TabsTab>, 'value' | 'render'> & {
  value: unknown
  nativeButton?: boolean
  render?: RenderProp<{
    active: boolean
    disabled: boolean
    orientation: 'horizontal' | 'vertical'
  }>
}

function TabsTrigger({
  className,
  value,
  render,
  nativeButton: _nativeButton,
  ...props
}: TabProps) {
  const { keys } = useTabs()
  return (
    <TabsTab
      value={keys.encode(value)}
      render={(attrs, state) =>
        renderElement(
          'button',
          {
            ...attrs,
            'data-slot': 'tabs-trigger',
            'data-active': state.selected ? '' : undefined,
            ...axisAttributes(attrs['data-orientation']),
          },
          render,
          {
            active: state.selected,
            disabled: state.disabled,
            orientation: attrs['data-orientation'],
          },
        )
      }
      className={cn(
        "relative inline-flex h-[calc(100%-1px)] flex-1 items-center justify-center gap-1.5 rounded-md border border-transparent px-1.5 py-0.5 text-sm font-medium whitespace-nowrap text-foreground/60 transition-[color,background-color,border-color,box-shadow] group-data-vertical/tabs:w-full group-data-vertical/tabs:justify-start hover:text-foreground focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/50 focus-visible:outline-1 focus-visible:outline-ring disabled:pointer-events-none disabled:opacity-50 has-data-[icon=inline-end]:pr-1 has-data-[icon=inline-start]:pl-1 aria-disabled:pointer-events-none aria-disabled:opacity-50 dark:text-muted-foreground dark:hover:text-foreground group-data-[variant=default]/tabs-list:data-active:shadow-sm group-data-[variant=line]/tabs-list:data-active:shadow-none [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*='size-'])]:size-4",
        'group-data-[variant=line]/tabs-list:bg-transparent group-data-[variant=line]/tabs-list:data-active:bg-transparent dark:group-data-[variant=line]/tabs-list:data-active:border-transparent dark:group-data-[variant=line]/tabs-list:data-active:bg-transparent',
        'data-active:bg-background data-active:text-foreground dark:data-active:border-input dark:data-active:bg-input/30 dark:data-active:text-foreground',
        'after:absolute after:bg-foreground after:opacity-0 after:transition-opacity group-data-horizontal/tabs:after:inset-x-0 group-data-horizontal/tabs:after:bottom-[-5px] group-data-horizontal/tabs:after:h-0.5 group-data-vertical/tabs:after:inset-y-0 group-data-vertical/tabs:after:-right-1 group-data-vertical/tabs:after:w-0.5 group-data-[variant=line]/tabs-list:data-active:after:opacity-100',
        className,
      )}
      {...props}
    />
  )
}

function TabsContent({
  className,
  value,
  render,
  ...props
}: Omit<StyledPart<typeof TabsPanel>, 'value'> & { value: unknown }) {
  const { keys } = useTabs()
  return (
    <TabsPanel
      value={keys.encode(value)}
      render={controlRender('div', 'tabs-content', render)}
      className={cn('flex-1 text-sm outline-none', className)}
      {...props}
    />
  )
}

export { Tabs, TabsContent, TabsList, TabsTrigger, tabsListVariants }
