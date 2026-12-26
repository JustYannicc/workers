/**
 * From T3 Code (apps/web/src/components/ui/toast.tsx at 72387102edd).
 * Copyright (c) 2026 T3 Tools Inc., MIT: see ade/NOTICE.
 *
 * Changed for iii: the console's buttons, icons and colours; one stack at the
 * top right; no expandable text, copy button, second action, toasts tied to a
 * thread or toasts at an element; a toast says whether it can be read.
 */
import { Toast } from '@base-ui/react/toast'
import { X } from '@iii-workers/icons'
import {
  type CSSProperties,
  type ReactNode,
  useEffect,
  useEffectEvent,
} from 'react'
import { Button, buttonVariants } from '@/components/shadcn/button'
import {
  buildVisibleToastLayout,
  shouldHideCollapsedToastContent,
} from '@/components/ui/toast-layout'
import { cn } from '@/lib/utils'

export interface ToastData {
  leadingIcon?: ReactNode
  /** Closes by itself after this long in front of the person. */
  dismissAfterVisibleMs?: number
  /** Whether it lies in front, or behind another one. */
  onReadable?: (readable: boolean) => void
}

type ToastManager = ReturnType<typeof Toast.createToastManager<ToastData>>
type ToastManagerListener = Parameters<ToastManager[' subscribe']>[0]
type ToastManagerEvent = Parameters<ToastManagerListener>[0]

/** Base UI's manager drops what is added before a provider listens. */
function createBufferedToastManager(): ToastManager {
  const manager = Toast.createToastManager<ToastData>()
  const listeners = new Set<ToastManagerListener>()
  const pending: ToastManagerEvent[] = []
  manager[' subscribe']((event) => {
    if (listeners.size === 0) {
      pending.push(event)
      return
    }
    for (const listener of listeners) listener(event)
  })
  return {
    ...manager,
    ' subscribe'(listener) {
      listeners.add(listener)
      for (const event of pending.splice(0)) listener(event)
      return () => {
        listeners.delete(listener)
      }
    },
  }
}

export const toastManager = createBufferedToastManager()

function ToastVisibleAutoDismiss({
  toastId,
  dismissAfterVisibleMs,
}: {
  toastId: string
  dismissAfterVisibleMs: number | undefined
}) {
  // It pauses on visibilitychange, focus and blur: only visible time counts.
  useEffect(() => {
    if (!dismissAfterVisibleMs || dismissAfterVisibleMs <= 0) return
    let remainingMs = dismissAfterVisibleMs
    let startedAtMs: number | null = null
    let timeoutId: number | undefined

    const pause = () => {
      if (startedAtMs === null) return
      remainingMs = Math.max(0, remainingMs - (Date.now() - startedAtMs))
      startedAtMs = null
      window.clearTimeout(timeoutId)
    }
    const start = () => {
      if (startedAtMs !== null) return
      startedAtMs = Date.now()
      timeoutId = window.setTimeout(
        () => toastManager.close(toastId),
        remainingMs,
      )
    }
    const syncTimer = () => {
      if (document.visibilityState === 'visible' && document.hasFocus()) start()
      else pause()
    }

    syncTimer()
    document.addEventListener('visibilitychange', syncTimer)
    window.addEventListener('focus', syncTimer)
    window.addEventListener('blur', syncTimer)
    return () => {
      document.removeEventListener('visibilitychange', syncTimer)
      window.removeEventListener('focus', syncTimer)
      window.removeEventListener('blur', syncTimer)
      pause()
    }
  }, [dismissAfterVisibleMs, toastId])

  return null
}

/** There as long as the toast it is in can be read. */
function ToastReadable({ onReadable }: Pick<ToastData, 'onReadable'>) {
  const tell = useEffectEvent((readable: boolean) => onReadable?.(readable))
  useEffect(() => {
    tell(true)
    return () => tell(false)
  }, [])
  return null
}

const consumeToastEscape: NonNullable<Toast.Root.Props['onKeyDown']> = (
  event,
) => {
  if (
    event.key !== 'Escape' ||
    !event.currentTarget.contains(
      event.currentTarget.ownerDocument.activeElement,
    )
  )
    return
  if (
    event.defaultPrevented ||
    event.nativeEvent.isComposing ||
    event.keyCode === 229
  )
    return event.preventBaseUIHandler()
  event.preventDefault()
  event.nativeEvent.stopPropagation()
}

export function ToastProvider({
  children,
  ...props
}: Omit<Toast.Provider.Props, 'toastManager'>) {
  return (
    <Toast.Provider toastManager={toastManager} {...props}>
      {children}
      <Toasts />
    </Toast.Provider>
  )
}

function Toasts() {
  const { toasts } = Toast.useToastManager<ToastData>()
  const layout = buildVisibleToastLayout(toasts)
  return (
    <Toast.Portal>
      <Toast.Viewport
        aria-label="Notifications"
        // viewport: phone chrome. Below the console's bar and the pane's: one that
        // waits for the person must not lie on their buttons.
        className="fixed top-[calc(var(--toast-inset)+var(--toast-header-offset))] right-(--toast-inset) z-100 mx-auto flex w-[calc(100%-var(--toast-inset)*2)] max-w-90 font-inter [--toast-header-offset:--spacing(28)] [--toast-inset:--spacing(4)] sm:[--toast-header-offset:--spacing(23)]"
        style={
          {
            '--toast-frontmost-height': `${layout.frontmostHeight}px`,
          } as CSSProperties
        }
      >
        {layout.items.map(({ toast, visibleIndex, offsetY }) => (
          <Toast.Root
            key={toast.id}
            className={cn(
              'absolute top-0 right-0 bottom-auto left-auto z-[calc(9999-var(--toast-index))] w-full origin-top overflow-visible rounded-lg bg-popover text-popover-foreground shadow-floating ring-1 ring-popover-edge select-none [transition:transform_.5s_cubic-bezier(.22,1,.36,1),opacity_.5s,height_.15s] motion-reduce:transition-none',
              'after:absolute after:top-full after:left-0 after:h-[calc(var(--toast-gap)+1px)] after:w-full',
              visibleIndex > 0
                ? 'not-data-expanded:[--toast-calc-height:var(--toast-frontmost-height)] data-expanded:[--toast-calc-height:max(var(--toast-frontmost-height,var(--toast-height)),var(--toast-height))]'
                : '[--toast-calc-height:max(var(--toast-frontmost-height,var(--toast-height)),var(--toast-height))]',
              '[--toast-gap:--spacing(3)] [--toast-peek:--spacing(3)] [--toast-scale:calc(max(0,1-(var(--toast-index)*.1)))] [--toast-shrink:calc(1-var(--toast-scale))]',
              // Base UI measures with height:auto; --toast-height as min-height would prevent shrinking.
              visibleIndex > 0
                ? 'not-data-expanded:h-(--toast-calc-height) data-expanded:h-auto'
                : 'h-auto',
              '[--toast-calc-offset-y:calc(var(--toast-offset-y)+var(--toast-index)*var(--toast-gap)+var(--toast-swipe-movement-y))]',
              'transform-[translateX(var(--toast-swipe-movement-x))_translateY(calc(var(--toast-swipe-movement-y)+(var(--toast-index)*var(--toast-peek))+(var(--toast-shrink)*var(--toast-calc-height))))_scale(var(--toast-scale))]',
              'data-limited:opacity-0',
              'data-expanded:transform-[translateX(var(--toast-swipe-movement-x))_translateY(var(--toast-calc-offset-y))]',
              'data-starting-style:transform-[translateX(calc(100%+var(--toast-inset)))_translateY(var(--toast-calc-offset-y))]',
              'data-ending-style:opacity-0',
              'data-ending-style:not-data-limited:not-data-swipe-direction:transform-[translateX(calc(100%+var(--toast-inset)))_translateY(var(--toast-calc-offset-y))]',
              'data-ending-style:data-[swipe-direction=right]:transform-[translateX(calc(var(--toast-swipe-movement-x)+100%+var(--toast-inset)))_translateY(var(--toast-calc-offset-y))]',
              'data-ending-style:data-[swipe-direction=up]:transform-[translateY(calc(var(--toast-swipe-movement-y)-100%-var(--toast-inset)))]',
            )}
            onKeyDown={
              toast.transitionStatus === 'ending'
                ? undefined
                : consumeToastEscape
            }
            style={
              {
                '--toast-index': visibleIndex,
                '--toast-offset-y': `${offsetY}px`,
              } as CSSProperties
            }
            swipeDirection={['right', 'up']}
            toast={toast}
          >
            {/* An update in place starts its time again. */}
            <ToastVisibleAutoDismiss
              key={`dismiss-${toast.updateKey}`}
              dismissAfterVisibleMs={toast.data?.dismissAfterVisibleMs}
              toastId={toast.id}
            />
            <div className="absolute -top-1.5 -right-1.5 z-20">
              <Toast.Close
                aria-label="Dismiss notification"
                render={
                  <Button
                    size="icon-xs"
                    variant="outline"
                    className="rounded-full"
                  />
                }
              >
                <X aria-hidden />
              </Toast.Close>
            </div>
            <Toast.Content
              data-toast-content=""
              render={(props, { expanded, behind }) => (
                <div {...props}>
                  {props.children}
                  {(expanded || !behind) &&
                  !toast.limited &&
                  toast.transitionStatus !== 'ending' ? (
                    <ToastReadable
                      key={toast.updateKey}
                      onReadable={toast.data?.onReadable}
                    />
                  ) : null}
                </div>
              )}
              className={cn(
                'pointer-events-auto flex min-h-0 items-center justify-between gap-1.5 overflow-y-visible py-3 pr-6 pl-3.5 text-sm transition-opacity duration-250 [overflow-x:clip] data-expanded:opacity-100',
                shouldHideCollapsedToastContent(
                  visibleIndex,
                  layout.items.length,
                ) &&
                  'not-data-expanded:pointer-events-none not-data-expanded:opacity-0',
              )}
            >
              <div className="flex min-h-0 min-w-0 flex-1 flex-col gap-0.5">
                <div className="flex min-w-0 gap-2">
                  {toast.data?.leadingIcon ? (
                    <div className="flex h-lh w-4 shrink-0 items-center justify-center">
                      {toast.data.leadingIcon}
                    </div>
                  ) : null}
                  <Toast.Title className="min-w-0 font-medium wrap-break-word" />
                </div>
                {toast.description ? (
                  <Toast.Description className="line-clamp-2 min-w-0 wrap-break-word text-muted-foreground" />
                ) : null}
              </div>
              {/* An update leaves out what is undefined, so none is ''. */}
              {toast.actionProps?.children ? (
                <Toast.Action
                  className={cn(buttonVariants({ size: 'xs' }), 'shrink-0')}
                />
              ) : null}
            </Toast.Content>
          </Toast.Root>
        ))}
      </Toast.Viewport>
    </Toast.Portal>
  )
}
