import type * as React from 'react'

export type StyledPart<T extends React.ElementType> = Omit<
  React.ComponentProps<T>,
  'className' | 'children'
> & { className?: string; children?: React.ReactNode }

export type FocusTarget =
  | boolean
  | React.RefObject<HTMLElement | null>
  | (() => HTMLElement | null | undefined | boolean)

export function focusTarget(target?: FocusTarget) {
  if (target === undefined || target === true) return undefined
  if (target === false) return 'none' as const
  return () => {
    const element = typeof target === 'function' ? target() : target.current
    return typeof element === 'boolean' ? undefined : element
  }
}
