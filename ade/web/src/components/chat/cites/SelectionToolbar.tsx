// Copyright (c) 2026 T3 Tools Inc. (MIT, see ade/NOTICE)
// From apps/web/src/components/chat/AssistantSelectionToolbar.tsx and
// AssistantSelectionMenu.tsx, with iii's Copy.

import {
  Check,
  Copy,
  MessageSquareQuote,
  MessagesSquare,
} from '@iii-workers/icons'
import {
  type MouseEvent,
  type RefObject,
  useEffect,
  useEffectEvent,
  useLayoutEffect,
  useRef,
  useState,
} from 'react'
import { createPortal } from 'react-dom'
import { Button } from '@/components/shadcn/button'
import { type Cite, MAX_QUOTE_CHARS } from '@/lib/cites/cite'
import {
  type CiteAnchor,
  captureSelection,
  citeOfSelection,
  TRANSCRIPT,
} from '@/lib/cites/selection'
import {
  isSelectionRectVisible,
  observeSelectionActions,
  resolveSelectionToolbarMaxWidth,
  resolveSelectionToolbarPosition,
  type SelectionPoint,
  selectionClipRects,
} from '@/lib/cites/selection-actions'
import { copyTextToClipboard } from '@/lib/clipboard'
import { PortalScope } from '@/lib/ui-scope'
import type { Message } from '@/types/chat'

interface Marked {
  cite: Cite
  message: Message
  anchor: CiteAnchor
  placement: Pick<
    Parameters<typeof resolveSelectionToolbarPosition>[0],
    'bounds' | 'selection' | 'anchorLeft' | 'release'
  >
}

/** What can be done with text marked in the transcript under `rootRef`. */
export function SelectionToolbar({
  rootRef,
  sessionId,
  messagesRef,
  onCite,
  onAskInSideChat,
}: {
  rootRef: RefObject<HTMLElement | null>
  sessionId: string
  messagesRef: RefObject<readonly Message[]>
  /** False keeps the selection. Absent where no message can be written. */
  onCite?: (cite: Cite, anchor: CiteAnchor) => boolean
  onAskInSideChat?: (text: string, message: Message) => void
}) {
  const [marked, setMarked] = useState<Marked | null>(null)
  const [copiedText, setCopiedText] = useState<string | null>(null)
  const toolbarRef = useRef<HTMLDivElement>(null)
  const actionsRef = useRef<ReturnType<typeof observeSelectionActions> | null>(
    null,
  )

  const onKeyDown = useEffectEvent((event: KeyboardEvent) => {
    const toolbar = toolbarRef.current
    if (
      !toolbar ||
      event.isComposing ||
      event.defaultPrevented ||
      toolbar.contains(event.target as Node) ||
      event.key !== 'Tab' ||
      event.shiftKey ||
      event.altKey ||
      event.ctrlKey ||
      event.metaKey
    ) {
      return
    }
    const action = toolbar.querySelector<HTMLButtonElement>('button:enabled')
    if (!action) return
    event.preventDefault()
    event.stopPropagation()
    action.focus({ preventScroll: true })
  })

  // Measured and placed beside the selection before paint: its size follows
  // the actions shown.
  useLayoutEffect(() => {
    const toolbar = toolbarRef.current
    if (!toolbar || !marked) return
    const viewport = { width: window.innerWidth, height: window.innerHeight }
    // Set before measuring: a narrow transcript wraps the actions, which
    // changes the height, and an earlier position near the right edge would
    // wrap them sooner.
    toolbar.style.left = '0px'
    toolbar.style.maxWidth = `${resolveSelectionToolbarMaxWidth({ bounds: marked.placement.bounds, viewport })}px`
    const position = resolveSelectionToolbarPosition({
      ...marked.placement,
      release: onCite ? (marked.placement.release ?? null) : null,
      size: { width: toolbar.offsetWidth, height: toolbar.offsetHeight },
      viewport,
    })
    toolbar.style.left = `${position.x}px`
    toolbar.style.top = `${position.y}px`
  })

  const read = useEffectEvent((release: SelectionPoint | null) => {
    const viewport = rootRef.current?.querySelector<HTMLElement>(TRANSCRIPT)
    const captured =
      viewport && captureSelection(viewport, document.getSelection())
    const found =
      captured && citeOfSelection(captured, messagesRef.current, sessionId)
    const bounds = viewport?.getBoundingClientRect()
    if (
      !viewport ||
      !found ||
      !bounds ||
      !isVisible(captured.range, viewport)
    ) {
      setMarked(null)
      return
    }
    setMarked({
      ...found,
      anchor: { source: captured.source, range: captured.range, viewport },
      placement: {
        bounds,
        selection: captured.range.getBoundingClientRect(),
        // The message's own edge, so selections without a release point share
        // one column.
        anchorLeft: captured.source.getBoundingClientRect().left,
        release,
      },
    })
  })

  useEffect(() => {
    const root = rootRef.current
    if (!root) return
    const actions = observeSelectionActions({
      element: root,
      getActionElement: () => toolbarRef.current,
      restoreAfterScroll: true,
      immediateMultiClick: true,
      onSelection: (release) => read(release),
      onDismiss: () => {
        setMarked(null)
        setCopiedText(null)
      },
    })
    actionsRef.current = actions
    const key = (event: KeyboardEvent) => onKeyDown(event)
    document.addEventListener('keydown', key, true)
    document.addEventListener('selectionchange', actions.selectionChanged)
    return () => {
      document.removeEventListener('keydown', key, true)
      document.removeEventListener('selectionchange', actions.selectionChanged)
      actions.dispose()
      actionsRef.current = null
    }
  }, [rootRef])

  if (!marked) return null
  const { cite: quote, message } = marked
  const copied = copiedText === quote.text
  const tooLong = quote.text.length > MAX_QUOTE_CHARS
  const dismiss = () => {
    actionsRef.current?.cancel()
    setMarked(null)
  }
  const done = () => {
    document.getSelection()?.removeAllRanges()
    dismiss()
  }
  const cite = (event: MouseEvent<HTMLButtonElement>) => {
    let { anchor } = marked
    // Keyboard activation reports detail 0. Keep the box clear of a finger.
    const touched =
      'pointerType' in event.nativeEvent &&
      event.nativeEvent.pointerType === 'touch'
    if (event.detail > 0 && !touched) {
      const source = anchor.source.getBoundingClientRect()
      anchor = {
        ...anchor,
        clickedAt: {
          x: event.clientX - source.left,
          y: event.clientY - source.top,
        },
      }
    }
    if (!tooLong && onCite?.(quote, anchor)) done()
  }
  return createPortal(
    <PortalScope>
      <div
        ref={toolbarRef}
        role="toolbar"
        tabIndex={-1}
        aria-label="Selection"
        data-selection-toolbar=""
        className="fixed z-50 flex flex-wrap gap-0.5 rounded-md bg-panel-raised p-0.5 shadow-floating"
        // Keep the selection: a press on a button would collapse it.
        onPointerDown={(event) => event.preventDefault()}
        onMouseDown={(event) => event.preventDefault()}
        onKeyDown={(event) => {
          event.stopPropagation()
          if (event.key === 'Escape' && !event.nativeEvent.isComposing) {
            event.preventDefault()
            dismiss()
          }
        }}
      >
        {onCite ? (
          <Button
            variant="quiet"
            size="sm"
            disabled={tooLong}
            aria-label={
              tooLong ? 'Selection is too long to cite' : 'Cite in the message'
            }
            onClick={cite}
          >
            <MessageSquareQuote aria-hidden />
            {tooLong ? 'Shorten the selection' : 'Cite'}
          </Button>
        ) : null}
        {onAskInSideChat ? (
          <Button
            variant="quiet"
            size="sm"
            onClick={() => {
              done()
              onAskInSideChat(quote.text, message)
            }}
          >
            <MessagesSquare aria-hidden />
            Ask in side chat
          </Button>
        ) : null}
        <Button
          variant="quiet"
          size="sm"
          onClick={() => {
            void copyTextToClipboard(quote.text).then((ok) => {
              if (ok) setCopiedText(quote.text)
            })
          }}
        >
          {copied ? <Check aria-hidden /> : <Copy aria-hidden />}
          {copied ? 'Copied' : 'Copy'}
        </Button>
      </div>
    </PortalScope>,
    document.body,
  )
}

/** Whether any marked line is on screen, inside every box that clips it. */
function isVisible(range: Range, viewport: HTMLElement): boolean {
  const bounds = viewport.getBoundingClientRect()
  if (!isSelectionRectVisible(range.getBoundingClientRect(), [bounds])) {
    return false
  }
  // A selection can cross blocks with different clipping ancestors.
  const common = range.commonAncestorContainer
  const walker = document.createTreeWalker(common, NodeFilter.SHOW_TEXT)
  let node = common.nodeType === Node.TEXT_NODE ? common : walker.nextNode()
  for (; node; node = walker.nextNode()) {
    if (!range.intersectsNode(node)) continue
    const parent = node.parentElement
    if (parent && getComputedStyle(parent).userSelect === 'none') continue
    const fragment = document.createRange()
    fragment.selectNodeContents(node)
    if (node === range.startContainer) {
      fragment.setStart(node, range.startOffset)
    }
    if (node === range.endContainer) fragment.setEnd(node, range.endOffset)
    if (!fragment.toString().trim()) continue
    const lines = Array.from(fragment.getClientRects())
    if (!lines.some((line) => isSelectionRectVisible(line, [bounds]))) continue
    const clips = [bounds, ...selectionClipRects(parent, viewport)]
    if (lines.some((line) => isSelectionRectVisible(line, clips))) return true
  }
  return false
}
