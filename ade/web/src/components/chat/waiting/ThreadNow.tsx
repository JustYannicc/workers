import {
  type ComponentProps,
  createContext,
  type ReactNode,
  use,
  useId,
  useLayoutEffect,
  useRef,
  useState,
} from 'react'
import { cn } from '@/lib/utils'

// Taken over from T3 Code (apps/web/src/components/chat/ThreadNow.tsx, MIT,
// notice in ade/NOTICE): the same lines, in iii's colours and sizes.

interface Disclosure {
  readonly open: boolean
  readonly setOpen: (open: boolean) => void
  readonly panelId: string
}
const DisclosureContext = createContext<Disclosure | null>(null)

export function useThreadNowDisclosure(): Disclosure {
  const context = use(DisclosureContext)
  if (!context) throw new Error('outside a line of ThreadNow')
  return context
}

/** A line of the chat's state for its end. */
export interface ThreadNowItem {
  readonly id: string
  readonly icon: ReactNode
  readonly title: ReactNode
  readonly description?: ReactNode
  readonly actions?: ReactNode
  readonly details?: ReactNode
}

/** A word that is a button. It keeps the text's size and gets a finger-sized
 *  area on touch. */
export function InlineButton({
  tone = 'default',
  className,
  ...props
}: ComponentProps<'button'> & { tone?: 'default' | 'muted' }) {
  return (
    <button
      type="button"
      data-slot="inline-button"
      className={cn(
        'relative cursor-pointer rounded-xs font-medium underline-offset-2 outline-none hover:underline focus-visible:ring-3 focus-visible:ring-ring/50 disabled:cursor-default disabled:no-underline disabled:opacity-50',
        'pointer-coarse:after:absolute pointer-coarse:after:-inset-x-1.5 pointer-coarse:after:-inset-y-3.5',
        tone === 'muted' ? 'text-ink-faint hover:text-ink' : 'text-ink',
        className,
      )}
      {...props}
    />
  )
}

/** One line of the chat's state: icon, title, detail, then actions. */
function ThreadNowLine({
  item,
  announce = false,
}: {
  readonly item: ThreadNowItem
  /** Spoken when it appears; only for something that needs the person. */
  readonly announce?: boolean
}) {
  const [open, setOpen] = useState(false)
  const panelId = useId()
  const textRef = useRef<HTMLSpanElement>(null)
  // Only layout knows whether the text fits. An action that would only repeat
  // the text shows when it does not.
  // biome-ignore lint/correctness/useExhaustiveDependencies: new words can overflow without a resize
  useLayoutEffect(() => {
    const words = textRef.current
    if (!words) return
    const measure = () =>
      words.parentElement?.toggleAttribute(
        'data-text-cut-off',
        words.scrollWidth > words.clientWidth,
      )
    measure()
    if (typeof ResizeObserver === 'undefined') return
    const observer = new ResizeObserver(measure)
    observer.observe(words)
    return () => observer.disconnect()
  }, [item])
  return (
    <DisclosureContext value={{ open, setOpen, panelId }}>
      <div data-thread-now="">
        <div className="group/now flex min-w-0 items-baseline gap-1.5 text-ink-faint text-sm">
          <span
            aria-hidden
            className="flex size-4 shrink-0 items-center justify-center self-center [&_svg]:size-4"
          >
            {item.icon}
          </span>
          {/* The actions stay outside: a clock in here would be read out
              every second. */}
          <span
            role={announce ? 'alert' : undefined}
            dir="auto"
            ref={textRef}
            className="min-w-0 truncate"
          >
            {item.title}
            {item.description ? (
              <>
                {' '}
                <span className="ms-0.5 opacity-75">{item.description}</span>
              </>
            ) : null}
          </span>
          {item.actions ? (
            <span className="ms-1.5 flex shrink-0 items-baseline gap-2.5">
              {item.actions}
            </span>
          ) : null}
        </div>
        {open ? item.details : null}
      </div>
    </DisclosureContext>
  )
}

/** What the chat is doing now, at its end: what needs the person, then what
 *  goes on without them. */
export function ThreadNow({
  attention,
  lines,
}: {
  readonly attention: ThreadNowItem | null
  readonly lines: readonly ThreadNowItem[]
}) {
  if (!attention && lines.length === 0) return null
  // One block: its lines stand closer together than messages do.
  return (
    <div className="flex min-w-0 flex-col gap-2">
      {attention ? (
        <ThreadNowLine key={attention.id} item={attention} announce />
      ) : null}
      {lines.map((line) => (
        <ThreadNowLine key={line.id} item={line} />
      ))}
    </div>
  )
}
