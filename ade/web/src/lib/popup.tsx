import { renderElement, type RenderProp } from '@ui-sdk/react/primitive'
import * as React from 'react'
import { createPortal } from 'react-dom'
import { PortalScope } from './ui-scope'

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

// Released worker styles still select the old trigger attribute.
export function popupTrigger<State extends { open: boolean }>(render?: RenderProp<State>): RenderProp<State> {
  return (props, state) =>
    renderElement('button', { ...props, 'data-popup-open': state.open ? '' : undefined }, render, state)
}

export function PopupPortal({
  children,
  container,
  keepMounted: _keepMounted, // UI SDK owns the lifetime of each part.
  ...props
}: React.ComponentProps<'div'> & {
  container?: HTMLElement | ShadowRoot | React.RefObject<HTMLElement | ShadowRoot | null> | null
  keepMounted?: boolean
}) {
  if (typeof document === 'undefined') return null
  const host = container && 'current' in container ? container.current : container
  return createPortal(
    <div className="contents" {...props}>
      <PortalScope>{children}</PortalScope>
    </div>,
    host ?? document.body,
  )
}

// Base UI portals must stay within the modal until their controls migrate.
const ModalHost = React.createContext<React.RefObject<HTMLDivElement | null> | undefined>(undefined)
export const useModalHost = () => React.useContext(ModalHost)

export function ModalChildren({ children }: { children: React.ReactNode }) {
  const host = React.useRef<HTMLDivElement>(null)
  return (
    <ModalHost.Provider value={host}>
      {children}
      <div className="contents" ref={host} />
    </ModalHost.Provider>
  )
}
