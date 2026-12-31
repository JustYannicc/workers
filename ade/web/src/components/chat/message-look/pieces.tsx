import {
  createContext,
  type ReactNode,
  useCallback,
  useContext,
  useId,
  useLayoutEffect,
  useMemo,
  useState,
} from 'react'
import { ConsoleScope } from '@/lib/ui-scope'

const NAMES = ['body', 'files', 'foot'] as const
type Name = (typeof NAMES)[number]
/** What a message is made of; `null` where it has no such piece. */
export type Pieces = Record<Name, ReactNode>

interface Shelf {
  pieces: Pieces
  /** Who places a piece, the first one first: only that one draws it. */
  placed: Record<Name, readonly string[]>
  place: (name: Name, id: string) => () => void
}

const ShelfContext = createContext<Shelf | null>(null)

function Piece({ name }: { name: Name }) {
  const shelf = useContext(ShelfContext)
  const id = useId()
  const place = shelf?.place
  useLayoutEffect(() => place?.(name, id), [place, name, id])
  if (!shelf) return null
  const [first] = shelf.placed[name]
  // Drawn at once, before it is known to be the only one: the row is measured
  // on its first layout. A second one is gone before it is painted.
  if (first !== undefined && first !== id) return null
  // Inside a worker's look these are still the console's.
  return <ConsoleScope>{shelf.pieces[name]}</ConsoleScope>
}

/** Always the same components, so a look draws again only for its own props. */
export const Body = () => (
  <div data-message-words="">
    <Piece name="body" />
  </div>
)
export const Files = () => <Piece name="files" />
export const Foot = () => <Piece name="foot" />

/**
 * Hands a message's pieces to what is inside. `rest` gets those that nobody
 * placed, in their usual order.
 */
export function PiecesShelf({
  pieces: { body, files, foot },
  children,
  rest,
}: {
  pieces: Pieces
  children: ReactNode
  rest: (left: ReactNode) => ReactNode
}) {
  const [placed, setPlaced] = useState<Shelf['placed']>({
    body: [],
    files: [],
    foot: [],
  })
  // The look has had its first layout: what isn't placed by then is left out.
  const [asked, setAsked] = useState(false)
  useLayoutEffect(() => setAsked(true), [])
  const place = useCallback((name: Name, id: string) => {
    setPlaced((now) => ({ ...now, [name]: [...now[name], id] }))
    return () =>
      setPlaced((now) => ({
        ...now,
        [name]: now[name].filter((other) => other !== id),
      }))
  }, [])
  const shelf = useMemo(
    () => ({ pieces: { body, files, foot }, placed, place }),
    [body, files, foot, placed, place],
  )
  const left = NAMES.filter(
    (name) => asked && placed[name].length === 0 && shelf.pieces[name] !== null,
  )
  return (
    <>
      <ShelfContext.Provider value={shelf}>{children}</ShelfContext.Provider>
      {left.length > 0
        ? rest(left.map((name) => <div key={name}>{shelf.pieces[name]}</div>))
        : null}
    </>
  )
}
