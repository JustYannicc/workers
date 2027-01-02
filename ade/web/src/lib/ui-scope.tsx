import {
  createContext,
  type ReactNode,
  useContext,
  useSyncExternalStore,
} from 'react'

const ExtensionScopeContext = createContext<string | undefined>(undefined)

export function ExtensionScopeProvider({
  scope,
  children,
}: {
  scope: string
  children: ReactNode
}) {
  return (
    <ExtensionScopeContext.Provider value={scope}>
      {children}
    </ExtensionScopeContext.Provider>
  )
}

export function useExtensionScope(): string | undefined {
  return useContext(ExtensionScopeContext)
}

export const InPopup = createContext(false)

/** Whether this is drawn inside a dialog, popover or sheet of ours. */
export const useInPopup = () => useContext(InPopup)

/**
 * Portalled shared UI remains under the worker's CSS scope. `display:
 * contents` keeps the wrapper out of positioning and layout while preserving
 * descendant selectors generated for `[data-iii-ui="worker"]`.
 */
export function PortalScope({ children }: { children: ReactNode }) {
  const scope = useExtensionScope()
  return (
    <InPopup.Provider value={true}>
      {scope ? (
        <div data-iii-ui={scope} style={{ display: 'contents' }}>
          {children}
        </div>
      ) : (
        children
      )}
    </InPopup.Provider>
  )
}

const containers = new Map<string, HTMLElement>()

/**
 * Where a popup is drawn that takes an element instead of wrapping itself: the
 * page's body, or for a worker one element there that carries its CSS scope.
 */
export function popupContainer(scope: string | undefined) {
  if (typeof document === 'undefined') return undefined
  if (!scope) return document.body
  let container = containers.get(scope)
  if (!container?.isConnected) {
    container = document.createElement('div')
    container.dataset.iiiUi = scope
    container.style.display = 'contents'
    document.body.append(container)
    containers.set(scope, container)
  }
  return container
}

// A DOM can exist while React renders to a string (including in jsdom).
const subscribe = () => () => {}
export function useClientRender() {
  return useSyncExternalStore(
    subscribe,
    () => true,
    () => false,
  )
}

/** Keep nested controls inside the popup that owns keyboard focus. */
export function usePopupContainer() {
  const scope = useExtensionScope()
  const nested = useInPopup()
  if (!useClientRender()) return null
  return nested ? undefined : popupContainer(scope)
}
