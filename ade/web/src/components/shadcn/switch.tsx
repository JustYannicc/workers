'use client'

import { Switch as SwitchPrimitive } from '@base-ui/react/switch'
import { createContext, useContext } from 'react'
import { cn } from '@/lib/utils'

/* A compact toggle. Track and thumb move on one 150ms ease-out; both are
   CSS transitions, so a second press mid-flight reverses from wherever the
   thumb is instead of restarting.

   `sm` is for rows of settings, in T3 Code's measures (MIT): a track of 18 by
   30px with a 14px thumb under a mouse, 22 by 38px with an 18px thumb under a
   finger. The touch area is 44px in both sizes. */
const SIZE = {
  default: { track: 'h-6 w-10 border border-transparent p-0.5', thumb: '' },
  sm: {
    track: 'h-5.5 w-9.5 p-0.5 pointer-fine:h-4.5 pointer-fine:w-7.5',
    thumb:
      'size-4.5 pointer-fine:size-3.5 pointer-fine:data-checked:translate-x-3',
  },
} as const

type SwitchSize = keyof typeof SIZE

/** The size of the switches in here that don't ask for one themselves, like
 *  those of a worker's form, which can't know what page it stands on. */
const SwitchSizeContext = createContext<SwitchSize>('default')
const SwitchSizeProvider = SwitchSizeContext.Provider

function Switch({
  className,
  size: ownSize,
  ...props
}: SwitchPrimitive.Root.Props & { size?: SwitchSize }) {
  const around = useContext(SwitchSizeContext)
  const size = ownSize ?? around
  return (
    <SwitchPrimitive.Root
      data-slot="switch"
      data-size={size}
      className={cn(
        'peer relative inline-flex shrink-0 cursor-pointer items-center rounded-full inset-shadow-xs transition-[background-color,box-shadow] duration-150 ease-out outline-none focus-visible:ring-3 focus-visible:ring-ring/50 data-disabled:cursor-not-allowed data-disabled:opacity-50 data-checked:bg-primary data-unchecked:bg-input data-unchecked:hover:bg-surface-active',
        SIZE[size].track,
        className,
      )}
      {...props}
    >
      {/* Takes the tap beside the track, so it must not ignore the pointer. */}
      <span
        className="absolute left-1/2 top-1/2 size-[max(100%,2.75rem)] -translate-1/2 pointer-fine:hidden"
        aria-hidden="true"
      />
      <SwitchPrimitive.Thumb
        data-slot="switch-thumb"
        className={cn(
          'pointer-events-none block size-5 rounded-full bg-background shadow-sm transition-transform duration-150 ease-out data-checked:translate-x-4 data-checked:bg-primary-foreground data-unchecked:translate-x-0 dark:data-unchecked:bg-foreground',
          SIZE[size].thumb,
        )}
      />
    </SwitchPrimitive.Root>
  )
}

export { Switch, SwitchSizeProvider }
