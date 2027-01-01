import {
  type CSSProperties,
  createContext,
  type KeyboardEvent,
  type ReactNode,
  useContext,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from 'react'
import { createHands, type Hands } from '@/lib/parts/hands'
import { ExtensionScopeProvider } from '@/lib/ui-scope'
import { cn } from '@/lib/utils'

/** What one piece does, and what is true about it. */
export interface PieceAct {
  /** What a screen reader says, whatever the look writes in it. */
  label: string
  /** Up and Down go through the pieces of one group, Left and Right to the next. */
  group: string
  /** Pieces of two groups that belong together: Left and Right stay in it. */
  row?: string
  /** Something about its row, not the row itself: Right goes there, not Tab. */
  aside?: true
  /** On or off, for a piece that is a choice. */
  pressed?: boolean
  /** For a piece that opens and closes something. */
  expanded?: boolean
  /** Why it does nothing now. */
  why?: string | null
  act: () => void
}

interface Shelf {
  acts: ReadonlyMap<string, PieceAct>
  hands: Hands
}

const ShelfContext = createContext<Shelf | null>(null)

/** How a look places a piece and makes it look. */
export interface PieceStyle {
  className?: string
  style?: CSSProperties
  children?: ReactNode
}

const PIECE = '[data-piece]'

/**
 * Something one can click in a worker's look. The look puts words, logo and
 * colours into it and never gets what it does: that runs after a click or a
 * key of the person's on this very piece.
 */
export function ClickPiece({
  name,
  className,
  style,
  children,
}: PieceStyle & { name: string }) {
  const shelf = useContext(ShelfContext)
  const piece = shelf?.acts.get(name)
  if (!shelf || !piece) return null
  const { label, group, row, aside, pressed, expanded, why, act } = piece
  const run = (element: HTMLElement) => {
    if (why) return
    act()
    // What it did may move the piece, and React then gives the focus back.
    requestAnimationFrame(() => {
      if (element.ownerDocument.activeElement === element)
        shelf.hands.give(element)
    })
  }
  return (
    // biome-ignore lint/a11y/useSemanticElements: a <button> is also clicked for a <label> somewhere else, and by Enter that began elsewhere.
    <div
      className={className}
      style={style}
      role="button"
      // One of each group takes Tab: `oneStopEach`.
      tabIndex={-1}
      data-piece={group}
      data-piece-row={row}
      data-piece-aside={aside}
      aria-label={why ? `${label}. ${why}` : label}
      aria-pressed={pressed}
      aria-expanded={expanded}
      aria-disabled={why ? true : undefined}
      title={why ?? undefined}
      onClick={(event) => {
        // One piece in another: the inner one was meant.
        event.stopPropagation()
        if (event.nativeEvent.isTrusted) run(event.currentTarget)
      }}
      onKeyDown={(event) => {
        if (event.key !== 'Enter' && event.key !== ' ') return
        event.stopPropagation()
        event.preventDefault()
        if (
          event.nativeEvent.isTrusted &&
          !event.repeat &&
          shelf.hands.hold(event.currentTarget)
        )
          run(event.currentTarget)
      }}
    >
      {children ?? label}
    </div>
  )
}

const piecesIn = (root: ParentNode, group?: string) =>
  Array.from(
    root.querySelectorAll<HTMLElement>(
      group === undefined ? PIECE : `[data-piece="${CSS.escape(group)}"]`,
    ),
  )

/** Where the group is entered: at what is chosen, else at its first piece. */
const entryOf = (pieces: readonly HTMLElement[]) =>
  pieces.find((piece) => piece.getAttribute('aria-pressed') === 'true') ??
  pieces[0]

/** Of each group one piece takes Tab; the arrow keys go to the others, and to
 *  what stands beside a row. */
function oneStopEach(root: HTMLElement) {
  const groups = new Set(piecesIn(root).map((piece) => piece.dataset.piece))
  for (const group of groups) {
    const pieces = piecesIn(root, group)
    const entry = entryOf(pieces)
    for (const piece of pieces) {
      const stop = piece === entry && !piece.dataset.pieceAside ? 0 : -1
      if (piece.tabIndex !== stop) piece.tabIndex = stop
    }
  }
}

/** Where an arrow key goes from a piece; undefined where it stays. */
function next(root: HTMLElement, from: HTMLElement, key: string) {
  const own = piecesIn(root, from.dataset.piece)
  if (key === 'ArrowDown') return own[own.indexOf(from) + 1]
  if (key === 'ArrowUp') return own[own.indexOf(from) - 1]
  if (key === 'Home') return own[0]
  if (key === 'End') return own.at(-1)
  const step = key === 'ArrowRight' ? 1 : key === 'ArrowLeft' ? -1 : 0
  if (step === 0) return undefined
  const groups = [
    ...new Set(piecesIn(root).map((piece) => piece.dataset.piece)),
  ]
  const { pieceRow } = from.dataset
  for (
    let at = groups.indexOf(from.dataset.piece) + step;
    at >= 0 && at < groups.length;
    at += step
  ) {
    const pieces = piecesIn(root, groups[at])
    const beside = pieces.find(
      (piece) => pieceRow && piece.dataset.pieceRow === pieceRow,
    )
    // What stands beside other rows is none of this one's.
    if (beside) return beside
    if (!pieces[0]?.dataset.pieceAside) return entryOf(pieces)
  }
  return undefined
}

/**
 * The area of a worker's look, with the pieces it can place. What it draws ends
 * at the edge of the area: what the console draws beside it stays in sight.
 */
export function PiecesFrame({
  scope,
  acts,
  hands: given,
  className,
  children,
}: {
  /** Whose styles count in here. */
  scope: string
  acts: ReadonlyMap<string, PieceAct>
  /** For a part that moves the focus itself. */
  hands?: Hands
  className?: string
  children: ReactNode
}) {
  const root = useRef<HTMLDivElement>(null)
  const [own] = useState(createHands)
  const hands = given ?? own
  useLayoutEffect(() => {
    const element = root.current
    if (!element) return
    const stop = hands.watch(element)
    oneStopEach(element)
    // A look draws when it likes, also without the console.
    const observer = new MutationObserver(() => oneStopEach(element))
    observer.observe(element, {
      childList: true,
      subtree: true,
      attributeFilter: ['aria-pressed', 'data-piece'],
    })
    return () => {
      observer.disconnect()
      stop()
    }
  }, [hands])
  const shelf = useMemo(() => ({ acts, hands }), [acts, hands])
  const move = (event: KeyboardEvent<HTMLElement>) => {
    const from = (event.target as Element).closest<HTMLElement>(PIECE)
    if (
      !event.nativeEvent.isTrusted ||
      !from ||
      !root.current ||
      event.altKey ||
      event.ctrlKey ||
      event.metaKey ||
      !hands.hold(from)
    )
      return
    const to = next(root.current, from, event.key)
    if (!to) return
    event.preventDefault()
    event.stopPropagation()
    hands.give(to)
  }
  return (
    <ExtensionScopeProvider scope={scope}>
      {/* biome-ignore lint/a11y/noStaticElementInteractions: the arrow keys go from piece to piece in it */}
      <div
        ref={root}
        data-iii-ui={scope}
        data-pieces-frame
        className={cn('isolate overflow-hidden contain-paint', className)}
        onKeyDown={move}
      >
        <ShelfContext.Provider value={shelf}>{children}</ShelfContext.Provider>
      </div>
    </ExtensionScopeProvider>
  )
}
