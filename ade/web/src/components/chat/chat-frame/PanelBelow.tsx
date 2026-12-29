import { ChevronDown, ChevronUp } from '@iii-workers/icons'
import {
  type CSSProperties,
  type ReactNode,
  useCallback,
  useEffect,
  useRef,
  useState,
} from 'react'
import { IconButton } from '@/components/ui/IconButton'

const FOLDED_KEY = 'iii-chat-panel-below-folded'

function readFolded(): boolean {
  try {
    return localStorage.getItem(FOLDED_KEY) === '1'
  } catch {
    return false
  }
}

/** The side panel under the conversation: its header row, and its content
 *  unless it is folded. It stays mounted while folded, as beside the chat. */
export function PanelBelow({
  height,
  header,
  expandRequest,
  collapseRequest,
  least = 0,
  children,
}: {
  height: number
  header: ReactNode
  /** Each new value unfolds it, or folds it. */
  expandRequest?: number
  collapseRequest?: number
  /** The height its content needs; it scrolls where there is less. */
  least?: number
  children: ReactNode
}) {
  const [folded, setFolded] = useState(readFolded)
  const content = useRef<HTMLDivElement>(null)
  const toggle = useRef<HTMLSpanElement>(null)
  const fold = useCallback((next: boolean) => {
    // What is folded away can't keep the caret: its button gets it.
    if (next && content.current?.contains(document.activeElement))
      toggle.current?.querySelector('button')?.focus()
    setFolded(next)
    try {
      localStorage.setItem(FOLDED_KEY, next ? '1' : '0')
    } catch {
      // Kept for this visit only.
    }
  }, [])
  const seen = useRef({ expandRequest, collapseRequest })
  useEffect(() => {
    const before = seen.current
    seen.current = { expandRequest, collapseRequest }
    if (expandRequest !== before.expandRequest) fold(false)
    else if (collapseRequest !== before.collapseRequest) fold(true)
  }, [expandRequest, collapseRequest, fold])
  return (
    <aside
      aria-label="Context pane"
      data-panel-below=""
      data-collapsed={folded || undefined}
      className="flex h-(--panel-height) shrink-0 flex-col border-t border-edge bg-sidebar data-[collapsed]:h-11"
      style={{ '--panel-height': `${height}px` } as CSSProperties}
    >
      <div className="flex h-11 shrink-0 items-center gap-1 px-2">
        <div className="flex min-w-0 flex-1 items-center gap-1 self-stretch">
          {header}
        </div>
        <span ref={toggle} className="flex">
          <IconButton
            label={folded ? 'Show context pane' : 'Hide context pane'}
            aria-expanded={!folded}
            size="sm"
            onClick={() => fold(!folded)}
          >
            {folded ? <ChevronUp aria-hidden /> : <ChevronDown aria-hidden />}
          </IconButton>
        </span>
      </div>
      <div
        ref={content}
        hidden={folded}
        className="min-h-0 flex-1 overflow-y-auto overscroll-contain"
      >
        <div
          className="flex h-full min-h-(--panel-least) flex-col"
          style={{ '--panel-least': `${least}px` } as CSSProperties}
        >
          {children}
        </div>
      </div>
    </aside>
  )
}
