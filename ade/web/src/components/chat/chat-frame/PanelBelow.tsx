import { ChevronDown, ChevronUp } from '@iii-workers/icons'
import {
  type CSSProperties,
  type ReactNode,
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
  children,
}: {
  height: number
  header: ReactNode
  /** Each new value unfolds it, or folds it. */
  expandRequest?: number
  collapseRequest?: number
  children: ReactNode
}) {
  const [folded, setFolded] = useState(readFolded)
  const fold = (next: boolean) => {
    setFolded(next)
    try {
      localStorage.setItem(FOLDED_KEY, next ? '1' : '0')
    } catch {
      // Kept for this visit only.
    }
  }
  const seen = useRef({ expandRequest, collapseRequest })
  useEffect(() => {
    const before = seen.current
    seen.current = { expandRequest, collapseRequest }
    if (expandRequest !== before.expandRequest) setFolded(false)
    else if (collapseRequest !== before.collapseRequest) setFolded(true)
  }, [expandRequest, collapseRequest])
  return (
    <aside
      aria-label="Context pane"
      data-panel-below=""
      data-collapsed={folded || undefined}
      className="flex shrink-0 flex-col border-t border-edge bg-sidebar data-[collapsed]:h-11 h-(--panel-height)"
      style={{ '--panel-height': `${height}px` } as CSSProperties}
    >
      <div className="flex h-11 shrink-0 items-center gap-1 px-2">
        <div className="flex min-w-0 flex-1 items-center gap-1 self-stretch">
          {header}
        </div>
        <IconButton
          label={folded ? 'Show context pane' : 'Hide context pane'}
          aria-expanded={!folded}
          size="sm"
          onClick={() => fold(!folded)}
        >
          {folded ? <ChevronUp aria-hidden /> : <ChevronDown aria-hidden />}
        </IconButton>
      </div>
      <div hidden={folded} className="min-h-0 flex-1 overflow-hidden">
        <div className="flex h-full flex-col">{children}</div>
      </div>
    </aside>
  )
}
