import {
  type ComponentType,
  type ReactNode,
  type RefObject,
  Suspense,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from 'react'
import {
  ClickPiece,
  type PieceAct,
  PiecesFrame,
} from '@/components/parts/pieces'
import { Button } from '@/components/shadcn/button'
import { ErrorBoundary } from '@/components/ui/ErrorBoundary'
import { usePart } from '@/hooks/use-part-choices'
import { requestComposerFocus } from '@/lib/composer-insert'
import { emptyChats } from '@/lib/empty-chat'
import { cn } from '@/lib/utils'
import type { EmptyChatProps, EmptyChatRow } from '@/types/injectable-ui'
import { PATIENCE_MS, useAfter } from '../../chat-parts/use-loaded-look'
import { Body as Piece, PiecesShelf } from '../message-look/pieces'
import { useWordsShown } from '../message-look/use-words-shown'
import { useEmptyChatLook } from './look-state'

/** Under this width an empty chat counts as narrow. */
const NARROW_PX = 560
const NO_ROWS: readonly EmptyChatRow[] = []
const Nothing = () => null
const nothing = () => {}
const STAND_IN = "This is the ADE's own."
const Row: EmptyChatProps['Row'] = ({ id, ...look }) => (
  <ClickPiece name={id} {...look} />
)

interface PlaceProps {
  place: 'above' | 'below'
  /** What the console draws here by itself. */
  own: ReactNode
  /** What can be started from here; none above the message box. The same array
   *  while none changed. */
  rows?: readonly EmptyChatRow[]
  /** What a press on one of them does: opens it, or puts its words in the
   *  message box. Never sends, and a look doesn't get it. */
  onPress?: (id: string) => void
  /** Something is typed: what stands below steps back but keeps its place. */
  dormant?: boolean
}

/**
 * One of the two places of an empty chat, above and below the message box. The
 * console's own draws it unless the person chose another look, and stands in
 * when that one is missing, late or broken.
 */
export function EmptyChatPart(props: PlaceProps) {
  const { offers, wanted } = usePart(emptyChats)
  const chosen = offers.find(({ key }) => key === wanted)
  if (chosen && 'whole' in chosen) return props.own
  if (chosen && 'Component' in chosen)
    return <Arranged key={wanted} Look={chosen.Component} {...props} />
  return <WorkersPlace key={wanted} wanted={wanted} {...props} />
}

function WorkersPlace({ wanted, ...props }: PlaceProps & { wanted: string }) {
  const look = useEmptyChatLook(wanted)
  const away = look.is === 'away' ? look : undefined
  // A moment for its code, only the first time: the place is kept.
  const waits = look.is === 'waiting'
  return (
    <>
      {look.is === 'drawn' ? (
        <Arranged
          Look={look.Body}
          scope={look.scope}
          onBroke={look.onBroke}
          {...props}
        />
      ) : (
        <div
          className={cn('contents', waits && 'invisible')}
          inert={waits || undefined}
          aria-busy={waits || undefined}
        >
          {props.own}
        </div>
      )}
      {props.place === 'above' ? (
        <>
          {/* Here before its words, so that a screen reader says them. */}
          <div role="status" className="sr-only">
            {away ? `${away.why} ${STAND_IN}` : ''}
          </div>
          {away ? <StandInNotice why={away.why} onRetry={away.retry} /> : null}
        </>
      ) : null}
    </>
  )
}

/** A look in its area, with the pieces it can place there. */
function Arranged({
  Look,
  scope,
  onBroke = nothing,
  place,
  own,
  rows = NO_ROWS,
  onPress = nothing,
  dormant = false,
}: PlaceProps & {
  Look: ComponentType<EmptyChatProps>
  /** The worker's, for its styles. None for a look of the console's own. */
  scope?: string
  onBroke?: () => void
}) {
  const below = place === 'below'
  const box = useRef<HTMLDivElement>(null)
  const narrow = useNarrow(box)
  const acts = useMemo(
    () =>
      new Map(
        rows.map(({ id, group, title }): [string, PieceAct] => [
          id,
          { label: title, group, act: () => onPress(id) },
        ]),
      ),
    [rows, onPress],
  )
  // The question says where the chat starts: it has to be seen.
  useWordsShown(box, below || !scope ? null : Look, onBroke, 'h1')
  const look = (
    <Look
      place={place}
      narrow={narrow}
      rows={rows}
      Question={below ? Nothing : Piece}
      Rows={below ? Piece : Nothing}
      Row={Row}
    />
  )
  return (
    <PiecesShelf
      pieces={{ body: own, files: null, foot: null }}
      // The question is always there; suggestions may be left out on purpose.
      rest={(left) => (below ? null : left)}
    >
      <div
        ref={box}
        data-empty-chat={place}
        data-dormant={(below && dormant) || undefined}
        inert={(below && dormant) || undefined}
        className={cn(
          'w-full min-w-0',
          // Around the console's own suggestions the margin is there already, and
          // around nothing there is none.
          below &&
            'composer-suggestions mt-6 flex flex-col empty:hidden! has-[>[data-pieces-frame]:empty]:hidden! [&_.composer-suggestions]:m-0!',
        )}
        // Inside the console's own suggestions too, only the person presses.
        onClickCapture={
          below && scope
            ? (event) => {
                if (!event.nativeEvent.isTrusted) event.stopPropagation()
              }
            : undefined
        }
      >
        {scope ? (
          <ErrorBoundary fallback={() => <Broke onBroke={onBroke} />}>
            {/* Room for a focus ring, which the area would cut. */}
            <PiecesFrame scope={scope} acts={acts} className="p-1">
              <Suspense fallback={<Waits onStuck={onBroke} />}>{look}</Suspense>
            </PiecesFrame>
          </ErrorBoundary>
        ) : (
          look
        )}
      </div>
    </PiecesShelf>
  )
}

function useNarrow(box: RefObject<HTMLElement | null>) {
  const [narrow, setNarrow] = useState(false)
  useLayoutEffect(() => {
    const element = box.current
    if (!element) return
    const read = () => setNarrow(element.clientWidth < NARROW_PX)
    read()
    if (typeof ResizeObserver === 'undefined') return
    const observer = new ResizeObserver(read)
    observer.observe(element)
    return () => observer.disconnect()
  }, [box])
  return narrow
}

/** The look waits for something of its own. The shelf has the question there
 *  meanwhile; after the time any look gets, the console's own takes over. */
function Waits({ onStuck }: { onStuck: () => void }): ReactNode {
  useAfter(PATIENCE_MS, onStuck)
  return null
}

/** Told before the hole is painted. */
function Broke({ onBroke }: { onBroke: () => void }): ReactNode {
  // biome-ignore lint/correctness/useExhaustiveDependencies: once, for the draw that threw.
  useLayoutEffect(() => onBroke(), [])
  return null
}

/** The notice goes with a click; the focus goes to the message box then. */
const keepFocus = () => requestAnimationFrame(() => requestComposerFocus())

function StandInNotice({
  why,
  onRetry,
}: {
  why: string
  onRetry?: () => void
}) {
  return (
    <div className="flex flex-wrap items-center justify-center gap-x-2 gap-y-1 font-inter text-xs text-ink-faint">
      <span className="wrap-anywhere">
        {why} {STAND_IN}
      </span>
      {onRetry ? (
        <Button
          variant="quiet"
          size="xs"
          onClick={() => {
            keepFocus()
            onRetry()
          }}
        >
          Try again
        </Button>
      ) : null}
      <Button
        variant="quiet"
        size="xs"
        onClick={() => {
          keepFocus()
          emptyChats.choose(emptyChats.standIn)
        }}
      >
        Keep this one
      </Button>
    </div>
  )
}
