/**
 * The send lock drawn as a padlock: the send button is the lock's body and a
 * shackle sits on top of it. A click on the shackle latches it down onto the
 * button (locked; Enter adds a line) or lifts it. While open it stays faint
 * until the send area is hovered or focused.
 *
 * Holding Shift alone in the composer previews the latch: Shift+Enter adds a
 * line instead of sending, so the lock shows it. The preview waits a beat and
 * any other key cancels it, so typing capitals doesn't flicker the shackle.
 * It is only shown, never kept; it lives in this component and reaches the
 * arrow through context, so the composer never renders again for it.
 */
import {
  createContext,
  type MouseEvent,
  type PointerEvent,
  type ReactNode,
  type RefObject,
  use,
  useEffect,
  useRef,
  useState,
} from 'react'
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from '@/components/shadcn/tooltip'
import { Pressable } from '@/components/ui/Pressable'
import { formatBinding, shortcutPlatform } from '@/lib/keybindings/bindings'
import { bindingsFor, matchesKeybinding } from '@/lib/keybindings/registry'
import { useSendKey } from '@/lib/send-key'
import { cn } from '@/lib/utils'
import type { SendLock } from './use-send-lock'

// Left leg, arc, right leg. Open: the right leg stops short of the body.
const CLOSED_SHACKLE = 'M4.5 15V7.5a5.5 5.5 0 0 1 11 0V15'
const OPEN_SHACKLE = 'M4.5 15V7.5a5.5 5.5 0 0 1 11 0V10'

/** True while the arrow inside a latch is struck through. */
const StruckContext = createContext(false)

export const SHIFT_PREVIEW_DELAY_MS = 200
export const LONG_PRESS_MS = 500

const composerAround = (anchor: RefObject<HTMLElement | null>) =>
  anchor.current?.closest<HTMLElement>('.composer-shell')

/** Shift held alone while the focus is in the composer around `anchor`. */
function useShiftHeld(
  anchor: RefObject<HTMLElement | null>,
  enabled: boolean,
): boolean {
  const [held, setHeld] = useState(false)
  useEffect(() => {
    const root = composerAround(anchor)
    if (!root || !enabled) return
    let timer: ReturnType<typeof setTimeout> | undefined
    const release = () => {
      clearTimeout(timer)
      setHeld(false)
    }
    const onKeyDown = (event: KeyboardEvent) => {
      const shiftAlone =
        event.key === 'Shift' &&
        !event.metaKey &&
        !event.ctrlKey &&
        !event.altKey
      if (!shiftAlone) return release()
      if (event.repeat) return
      clearTimeout(timer)
      timer = setTimeout(() => setHeld(true), SHIFT_PREVIEW_DELAY_MS)
    }
    const onKeyUp = (event: KeyboardEvent) => {
      if (event.key === 'Shift') release()
    }
    const onFocusOut = (event: FocusEvent) => {
      if (!root.contains(event.relatedTarget as Node | null)) release()
    }
    // Captured: the editor stops some keys, and each of them ends the preview.
    root.addEventListener('keydown', onKeyDown, true)
    root.addEventListener('keyup', onKeyUp, true)
    root.addEventListener('focusout', onFocusOut)
    window.addEventListener('blur', release)
    document.addEventListener('visibilitychange', release)
    return () => {
      release()
      root.removeEventListener('keydown', onKeyDown, true)
      root.removeEventListener('keyup', onKeyUp, true)
      root.removeEventListener('focusout', onFocusOut)
      window.removeEventListener('blur', release)
      document.removeEventListener('visibilitychange', release)
    }
  }, [anchor, enabled])
  return held
}

/**
 * A finger that rests on the send button turns the lock too: the shackle is a
 * small target. The click that ends the press neither sends nor turns it back.
 */
function useLongPress(toggle: () => void) {
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined)
  const from = useRef({ x: 0, y: 0 })
  const turned = useRef(false)
  const cancel = () => clearTimeout(timer.current)
  useEffect(() => () => clearTimeout(timer.current), [])
  return {
    onPointerDown: (event: PointerEvent) => {
      turned.current = false
      if (event.pointerType !== 'touch') return
      from.current = { x: event.clientX, y: event.clientY }
      cancel()
      timer.current = setTimeout(() => {
        turned.current = true
        toggle()
      }, LONG_PRESS_MS)
    },
    onPointerMove: (event: PointerEvent) => {
      const { x, y } = from.current
      // A finger that scrolls is not resting.
      if (Math.hypot(event.clientX - x, event.clientY - y) > 10) cancel()
    },
    onPointerUp: cancel,
    onPointerCancel: cancel,
    onClickCapture: (event: MouseEvent) => {
      if (!turned.current) return
      turned.current = false
      event.preventDefault()
      event.stopPropagation()
    },
    // The browser's own long press: a menu, or a selection.
    onContextMenu: (event: MouseEvent) => {
      if (turned.current) event.preventDefault()
    },
  }
}

/** The lock's shortcut, while the focus is in this composer. */
function useLockShortcut(
  anchor: RefObject<HTMLElement | null>,
  toggle: () => void,
): void {
  useEffect(() => {
    const root = composerAround(anchor)
    if (!root) return
    const onKeyDown = (event: KeyboardEvent) => {
      if (!matchesKeybinding('composer.toggleSendLock', event)) return
      event.preventDefault()
      // Not only for the page: the old composer mounts a second, hidden lock.
      event.stopImmediatePropagation()
      if (!event.repeat) toggle()
    }
    root.addEventListener('keydown', onKeyDown, true)
    return () => root.removeEventListener('keydown', onKeyDown, true)
  }, [anchor, toggle])
}

/** The send button as a padlock. Without a `lock` it is the button alone. */
export function SendLockLatch({
  lock,
  children,
}: {
  lock: SendLock | undefined
  children: ReactNode
}) {
  return lock ? <Latch lock={lock}>{children}</Latch> : children
}

function Latch({ lock, children }: { lock: SendLock; children: ReactNode }) {
  const { on, toggle } = lock
  const anchorRef = useRef<HTMLSpanElement>(null)
  // With Shift+Enter as the send key, Shift is on the way to sending.
  const previews = useSendKey() !== 'shift-enter'
  const latched = useShiftHeld(anchorRef, previews) || on
  useLockShortcut(anchorRef, toggle)
  const longPress = useLongPress(toggle)
  const platform = shortcutPlatform()
  const keys = formatBinding(
    bindingsFor('composer.toggleSendLock', platform)[0] ?? '',
    platform,
  ).join(platform === 'mac' ? '' : '+')

  return (
    <span
      ref={anchorRef}
      data-send-lock={latched ? 'closed' : 'open'}
      className="group/send-lock relative inline-flex shrink-0 pointer-coarse:select-none"
      {...longPress}
    >
      <Tooltip>
        <TooltipTrigger
          render={
            <Pressable
              aria-pressed={on}
              aria-label="Lock sending"
              // The caret stays where the person writes.
              onPointerDown={(event) => event.preventDefault()}
              onClick={toggle}
              className={cn(
                // On top: on a touch screen the send button takes taps a little
                // beyond its edge, and one meant for the shackle would send.
                'absolute bottom-full left-1/2 z-10 -mb-1.5 h-4 w-5 -translate-x-1/2 rounded-t-full',
                // Wider for a finger, but not up into the text: a tap at the end
                // of a line sets the caret.
                'pointer-coarse:before:absolute pointer-coarse:before:-inset-x-3 pointer-coarse:before:-top-2 pointer-coarse:before:bottom-0',
                latched
                  ? 'text-ink'
                  : 'text-ink-faint opacity-40 group-focus-within/send-lock:opacity-100 group-hover/send-lock:opacity-100 hover:text-ink',
              )}
            />
          }
        >
          {/* The legs end at the button's edge: a dimmed button, or an empty
              one without a fill, would show them. */}
          <span className="absolute inset-x-0 -top-1 bottom-1.25 overflow-hidden">
            <svg
              width="20"
              height="16"
              viewBox="0 0 20 16"
              fill="none"
              aria-hidden="true"
              className={cn(
                'mt-1 transition-transform duration-150 motion-reduce:transition-none',
                latched ? 'translate-y-0' : '-translate-y-1',
              )}
            >
              <path
                d={latched ? CLOSED_SHACKLE : OPEN_SHACKLE}
                stroke="currentColor"
                strokeWidth="1.8"
                strokeLinecap="round"
              />
            </svg>
          </span>
        </TooltipTrigger>
        <TooltipContent>
          {on
            ? `Unlock sending · ${keys}`
            : `Lock sending: Enter adds a line until you unlock · ${keys}`}
        </TooltipContent>
      </Tooltip>
      <StruckContext value={latched}>{children}</StruckContext>
    </span>
  )
}

/** In the send button, over its arrow: a strike while the latch is closed. */
export function SendLockStrike() {
  if (!use(StruckContext)) return null
  return (
    <svg
      viewBox="0 0 14 14"
      fill="none"
      aria-hidden="true"
      className="pointer-events-none absolute inset-0 m-auto size-4"
    >
      <path
        d="M2.5 11.5L11.5 2.5"
        stroke="currentColor"
        strokeWidth="1.8"
        strokeLinecap="round"
      />
    </svg>
  )
}
