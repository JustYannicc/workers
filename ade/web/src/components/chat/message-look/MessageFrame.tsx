import { Bot, Inbox, User } from '@iii-workers/icons'
import {
  createContext,
  type ReactNode,
  type RefObject,
  useContext,
  useId,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from 'react'
import { Button } from '@/components/shadcn/button'
import { ErrorBoundary } from '@/components/ui/ErrorBoundary'
import { usePart } from '@/hooks/use-part-choices'
import { markPartStarting, markPartThrew, partThrew } from '@/lib/chat-parts'
import { HeldPicturesContext } from '@/lib/markdown'
import {
  type MessageLook,
  messageLooks,
  messageMark,
} from '@/lib/message-looks'
import { ExtensionScopeProvider } from '@/lib/ui-scope'
import { useLoadedLook } from '../../chat-parts/use-loaded-look'
import { Body, Files, Foot, type Pieces, PiecesShelf } from './pieces'
import { useWordsShown } from './use-words-shown'
import './message-look.css'

/** Under this width a conversation counts as narrow. */
const NARROW_PX = 560

interface Place {
  look: MessageLook
  /** The worker it comes from, for its styles. */
  scope?: string
  narrow: boolean
  /** Nobody typed what stands in this chat as the person's. */
  sent: boolean
  onBroke: () => void
}

const PlaceContext = createContext<Place | null>(null)

/** The look to draw a message in; `null` for the console's own bubble. */
export const useMessageLook = () => useContext(PlaceContext)?.look ?? null

const names = new WeakMap<object, string>()
let named = 0
/** The same for the same code. */
function nameOf(code: object): string {
  const name = names.get(code) ?? String(++named)
  names.set(code, name)
  return name
}

/**
 * One look for a whole conversation: when it fails in one message, all of them
 * go back to the console's own. New code of it is tried again.
 */
export function MessageLookPlace({
  list,
  sent,
  children,
}: {
  list: RefObject<HTMLElement | null>
  /** No person started this chat, so its messages aren't said to be theirs. */
  sent: boolean
  children: ReactNode
}) {
  const { offers, wanted } = usePart(messageLooks)
  const [narrow, setNarrow] = useState(false)
  const chosen = offers.find((offer) => offer.key === wanted)
  const part = chosen && 'load' in chosen ? chosen : undefined
  const mark = messageMark(wanted)
  const { state, retry } = useLoadedLook(mark, part)
  const [broken, setBroken] = useState<unknown>()
  const Loaded = state.is === 'ready' ? state.Body : undefined
  // Of the code that is drawn: new code may be on its way already.
  const revision = state.is === 'ready' ? state.revision : undefined
  const threw = revision !== undefined && partThrew(mark) === revision
  const look = useMemo<MessageLook | null>(() => {
    if (chosen && 'Component' in chosen) return chosen
    return part && Loaded ? { ...part, Component: Loaded } : null
  }, [chosen, part, Loaded])
  const drawn = look !== null && look.Component !== broken && !threw
  // A first draw that hangs its tab leaves this mark behind: the same code
  // isn't tried again by itself.
  const id = useId()
  const start = useMemo(
    () =>
      revision !== undefined && drawn
        ? markPartStarting(mark, revision, id)
        : undefined,
    [mark, revision, drawn, id],
  )
  useLayoutEffect(() => start?.end(), [start])
  useLayoutEffect(() => {
    const element = list.current
    if (!drawn || !element) return
    const read = () => setNarrow(element.clientWidth < NARROW_PX)
    read()
    if (typeof ResizeObserver === 'undefined') return
    const observer = new ResizeObserver(read)
    observer.observe(element)
    return () => observer.disconnect()
  }, [drawn, list])
  const place = useMemo<Place | null>(
    () =>
      look && drawn
        ? {
            look,
            scope: part?.scope,
            narrow,
            sent,
            onBroke: () => {
              if (revision !== undefined) markPartThrew(mark, revision)
              setBroken(() => look.Component)
            },
          }
        : null,
    [look, drawn, part, mark, revision, narrow, sent],
  )
  const why = drawn
    ? null
    : !chosen
      ? `${wanted} isn't running.`
      : state.is === 'hung'
        ? `${chosen.title} didn't finish drawing last time.`
        : state.is === 'failed'
          ? `${chosen.title} couldn't be loaded.`
          : look
            ? `${chosen.title} stopped working.`
            : part && state.is === 'late'
              ? `${chosen.title} is still loading.`
              : null
  return (
    <>
      <PlaceContext.Provider value={place}>{children}</PlaceContext.Provider>
      <div role="status" className="message-frame-why" hidden={!why}>
        {why ? (
          <>
            <span>{why} Messages are drawn as the ADE's own.</span>
            {chosen ? (
              <Button
                variant="quiet"
                size="xs"
                onClick={() => {
                  setBroken(undefined)
                  retry()
                }}
              >
                Try again
              </Button>
            ) : null}
            <Button
              variant="quiet"
              size="xs"
              onClick={() => messageLooks.choose(messageLooks.standIn)}
            >
              Keep these
            </Button>
          </>
        ) : null}
      </div>
    </>
  )
}

/**
 * A message in a look. The look has the box in the middle and nothing else:
 * who wrote it, the buttons for held pictures and what others add stand
 * outside, drawn by the console.
 */
export function MessageFrame({
  from,
  at,
  continues = false,
  working = false,
  name,
  before,
  after,
  ...pieces
}: Pieces & {
  from: 'person' | 'agent'
  at: number
  continues?: boolean
  working?: boolean
  /** The agent, and what it answered with. */
  name?: ReactNode
  before?: ReactNode
  after?: ReactNode
}) {
  const place = useContext(PlaceContext)
  const [held, setHeld] = useState<HTMLElement | null>(null)
  const box = useRef<HTMLDivElement>(null)
  useWordsShown(box, place?.scope && place.look.Component, () =>
    place?.onBroke(),
  )
  if (!place) return null
  const { look, scope, narrow, sent, onBroke } = place
  const Look = look.Component
  const empty = Object.values(pieces).every((piece) => piece === null)
  return (
    <article
      className="chat-message message-frame"
      data-message-role={from === 'person' ? 'user' : 'assistant'}
      data-continuation={continues ? '' : undefined}
      data-author={narrow ? 'above' : look.author}
    >
      <Author from={from} sent={sent} continues={continues} name={name} />
      <div className="message-frame-main">
        {before}
        {empty ? null : (
          <HeldPicturesContext.Provider value={held}>
            {/* A shelf of its own for each look: the words are there on its
                first layout, or the list would shrink and lose its place. */}
            <PiecesShelf
              key={nameOf(Look)}
              pieces={pieces}
              rest={(left) => <div className="message-frame-rest">{left}</div>}
            >
              <div ref={box} className="message-frame-look">
                <ErrorBoundary fallback={() => <Broke onBroke={onBroke} />}>
                  <Scoped scope={scope}>
                    <Look
                      from={from}
                      at={at}
                      continues={continues}
                      working={working}
                      narrow={narrow}
                      Body={Body}
                      Files={Files}
                      Foot={Foot}
                    />
                  </Scoped>
                </ErrorBoundary>
              </div>
            </PiecesShelf>
          </HeldPicturesContext.Provider>
        )}
        <div ref={setHeld} className="message-frame-held" />
        {after}
      </div>
    </article>
  )
}

/** Where the worker's styles count: in the look's box and nowhere else. */
function Scoped({ scope, children }: { scope?: string; children: ReactNode }) {
  if (!scope) return children
  return (
    <ExtensionScopeProvider scope={scope}>
      <div data-iii-ui={scope}>{children}</div>
    </ExtensionScopeProvider>
  )
}

/** Told before the hole is painted. */
function Broke({ onBroke }: { onBroke: () => void }) {
  // biome-ignore lint/correctness/useExhaustiveDependencies: once, for the draw that threw.
  useLayoutEffect(() => onBroke(), [])
  return null
}

/** Who wrote it, on every message. The marks differ in shape, not only in
 *  colour: round for the person, square for an agent, open for what was sent. */
function Author({
  from,
  sent,
  continues,
  name,
}: {
  from: 'person' | 'agent'
  sent: boolean
  continues: boolean
  name?: ReactNode
}) {
  const kind = from === 'agent' ? 'agent' : sent ? 'sent' : 'person'
  const Mark = { agent: Bot, sent: Inbox, person: User }[kind]
  const words = { agent: 'Agent', sent: 'Sent to this chat', person: 'You' }
  return (
    <header className="message-frame-author" data-kind={kind}>
      <span className="message-frame-mark" aria-hidden>
        <Mark className="size-4" />
      </span>
      {continues ? (
        <span className="sr-only">{words[kind]}</span>
      ) : (
        <span className="message-frame-name">{name ?? words[kind]}</span>
      )}
    </header>
  )
}
