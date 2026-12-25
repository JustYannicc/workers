import {
  createContext,
  type ReactNode,
  use,
  useEffect,
  useRef,
  useState,
} from 'react'
import { problemOf, runAction } from '../api/calls'
import type { ItemAction, ItemAnswer } from '../types'
import { ActionDialog } from './ActionDialog'
import { opensDialog, wordsOf } from './allowed-actions'
import { dropSent, keepWords } from './drafts'
import { draftsKey } from './files/review-drafts'
import {
  addOpen,
  dropOpen,
  failOpen,
  findLeft,
  type OpenWrite,
  useOpen,
} from './open-writes'
import { beforeOf, isThere, type Outcome, outcomeOf } from './outcome'
import { alone, setLast, useWrites } from './writes'

export type Extra = Record<string, unknown>

export interface Question {
  action: ItemAction
  /** Filled in already, for example with a comment that was begun. */
  filled: Extra
  /**
   * What goes along from the drafts as they are when it is sent. `null` when
   * another window has sent them while the question stood here.
   */
  still?: () => Extra | null
  about?: string
  onDone?: () => void
  /** The ids of the comments on lines that go along, once it is sent. */
  comments?: () => string[]
  /** An earlier one that nobody knew about has turned out to be done. */
  settled?: Outcome
}

export interface ItemActions {
  worker: string
  /** With the commit the person sees. */
  answer: ItemAnswer
  /** What people call the service. */
  service: string
  /** Where what was begun on this item is kept. */
  drafts: string
  /** The commit or the base has changed since; it isn't loaded yet. */
  moved: 'head' | 'base' | null
  /** One write at a time. */
  busy: ItemAction | null
  /** What became of the last write, and of those nobody knows about yet. */
  outcomes: (Outcome & { id: string; dismiss: () => void })[]
  /** `about`: the entry of the conversation. */
  run: (
    action: ItemAction,
    /** As a function when it comes from drafts: another window may have sent
     * them by the time this one may write. `null`: nothing is left to send. */
    extra?: Extra | (() => Extra | null),
    about?: string,
    /** Once it is there. When that is known late, the drafts are cleared. */
    onDone?: () => void,
    /** What of it comes from the drafts. */
    from?: Pick<Question, 'comments'> & Partial<Pick<Question, 'filled'>>,
  ) => Promise<Outcome>
  /** Opens the dialog. */
  ask: (question: Question) => void
  /** Does it at once, or asks first where the action wants that. */
  start: (action: ItemAction, about?: string) => void
}

const ItemActionsContext = createContext<ItemActions | null>(null)

export function useItemActions(): ItemActions {
  const actions = use(ItemActionsContext)
  if (!actions) throw new Error('Outside of an item')
  return actions
}

export function ItemActionsProvider({
  worker,
  answer,
  latest,
  service,
  moved,
  me,
  readAgain,
  children,
}: Pick<ItemActions, 'worker' | 'answer' | 'service' | 'moved'> & {
  /** As it is now, also when newer commits wait. */
  latest: ItemAnswer
  /** The person's `id` at the service, where it is known. */
  me?: string | null
  /** `null` when it couldn't be read. */
  readAgain: () => Promise<ItemAnswer | null>
  children: ReactNode
}) {
  const key = draftsKey(worker, answer.item.id)
  const { busy, last } = useWrites(key)
  const open = useOpen(key)
  // The newest reading, also between the steps of one review.
  const newest = useRef(latest)
  useEffect(() => {
    newest.current = latest
  }, [latest])
  const [question, setQuestion] = useState<Question | null>(null)

  const run: ItemActions['run'] = async (
    action,
    what = {},
    about,
    onDone,
    from,
  ) => {
    let outcome: Outcome = {
      became: 'refused',
      text: 'Something else is still on its way, here or in another window. Nothing was sent.',
    }
    const begun = await alone(key, action, async () => {
      setLast(key, null)
      const extra = typeof what === 'function' ? what() : what
      if (extra === null) {
        outcome = {
          became: 'done',
          text: 'It was sent or changed in another window. Nothing was sent from here.',
          note: 'missing',
        }
        setLast(key, outcome)
        return
      }
      const id = crypto.randomUUID()
      const before = beforeOf(newest.current)
      const facts = { action, extra, about, before }
      addOpen(key, {
        ...facts,
        id,
        at: Date.now(),
        since: before.read_at,
        from: { filled: from?.filled, comments: from?.comments?.() },
      })
      let failure: unknown = null
      let said: unknown = null
      try {
        said = await runAction(action, extra)
      } catch (error) {
        failure = error ?? new Error('No answer came.')
      }
      const after = await readAgain()
      if (after) newest.current = after
      outcome = outcomeOf({ ...facts, failure, said, after, me })
      if (outcome.became === 'unsure') {
        const { code, message } = problemOf(failure)
        failOpen(key, id, {
          failure: { code, message },
          since: after?.read_at ?? before.read_at,
          text: outcome.text,
        })
        return
      }
      setLast(key, outcome)
      if (isThere(outcome)) onDone?.()
      dropOpen(key, id)
    })
    // Said like everything else: who pressed it has to know.
    if (!begun) setLast(key, outcome)
    return outcome
  }

  // One without an answer that this window doesn't wait for: another window
  // does, or nobody any more.
  const isElsewhere = !busy && open.some(({ failure }) => !failure)
  const reread = useRef(readAgain)
  useEffect(() => {
    reread.current = readAgain
  }, [readAgain])
  useEffect(() => {
    if (!isElsewhere) return
    const look = async () => {
      const left = await findLeft(key)
      if (left.length === 0) return
      for (const one of left) {
        keepWords(key, one)
        // What is on the screen may have been read before it was sent.
        const { read_at } = newest.current
        failOpen(key, one.id, {
          failure: { code: 'timeout', message: 'The page was closed.' },
          since: read_at > one.since ? read_at : one.since,
          text: `“${wordsOf(one.action).label}” may have been done: the page was closed before an answer came. Look before you repeat it.`,
        })
      }
      await reread.current()
    }
    void look()
    const timer = setInterval(() => void look(), 5_000)
    return () => clearInterval(timer)
  }, [isElsewhere, key])

  const unknown = open.filter(({ failure }) => failure)
  const textOf = (one: OpenWrite) =>
    latest.read_at > one.since
      ? outcomeOf({ ...one, failure: one.failure, after: latest, me }).text
      : (one.text ?? '')
  // A later reading can still show what no answer came for.
  useEffect(() => {
    for (const one of open) {
      const { failure } = one
      // An older reading, such as another window has, says nothing about it.
      if (!failure || latest.read_at <= one.since) continue
      const outcome = outcomeOf({ ...one, failure, after: latest, me })
      if (outcome.became === 'unsure') continue
      if (isThere(outcome)) dropSent(key, one)
      dropOpen(key, one.id)
      setLast(key, outcome)
      // Asked once more meanwhile: it has to know what became of it.
      setQuestion((now) =>
        now?.action.action === one.action.action && now.about === one.about
          ? { ...now, settled: outcome }
          : now,
      )
    }
  }, [open, key, latest, me])

  const ask = (next: Question) => {
    setLast(key, null)
    setQuestion(next)
  }
  const value: ItemActions = {
    worker,
    answer,
    service,
    drafts: key,
    moved,
    busy,
    outcomes: [
      ...(last ? [{ ...last, dismiss: () => setLast(key, null) }] : []),
      ...unknown.map((one) => ({
        became: 'unsure' as const,
        text: textOf(one),
        id: one.id,
        dismiss: () => dropOpen(key, one.id),
      })),
    ],
    run,
    ask,
    start: (action, about) => {
      if (opensDialog(action)) ask({ action, filled: {}, about })
      else void run(action, {}, about)
    },
  }
  return (
    <ItemActionsContext value={value}>
      {children}
      {question ? (
        <ActionDialog question={question} onClose={() => setQuestion(null)} />
      ) : null}
    </ItemActionsContext>
  )
}
