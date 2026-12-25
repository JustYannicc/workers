import { createContext, type ReactNode, use, useEffect, useState } from 'react'
import { runAction } from '../api/calls'
import type { ItemAction, ItemAnswer } from '../types'
import { ActionDialog } from './ActionDialog'
import { opensDialog } from './allowed-actions'
import { draftsKey } from './files/review-drafts'
import { isThere, type Outcome, outcomeOf } from './outcome'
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
  outcome: Outcome | null
  dismiss: () => void
  /** `about`: the entry of the conversation. */
  run: (
    action: ItemAction,
    /** As a function when it comes from drafts: another window may have sent
     * them by the time this one may write. `null`: nothing is left to send. */
    extra?: Extra | (() => Extra | null),
    about?: string,
    /** Once it is there, however late that is known. */
    onDone?: () => void,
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
  readAgain,
  children,
}: Pick<ItemActions, 'worker' | 'answer' | 'service' | 'moved'> & {
  /** As it is now, also when newer commits wait. */
  latest: ItemAnswer
  /** `null` when it couldn't be read. */
  readAgain: () => Promise<ItemAnswer | null>
  children: ReactNode
}) {
  const key = draftsKey(worker, answer.item.id)
  const { busy, last } = useWrites(key)
  const [question, setQuestion] = useState<Question | null>(null)

  const run: ItemActions['run'] = async (action, what = {}, about, onDone) => {
    const before = latest
    const nothing = {
      action,
      extra: {},
      about,
      before,
      failure: null,
      said: null,
    }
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
        }
        setLast(key, { ...nothing, outcome })
        return
      }
      let failure: unknown = null
      let said: unknown = null
      try {
        said = await runAction(action, extra)
      } catch (error) {
        failure = error ?? new Error('No answer came.')
      }
      const after = await readAgain()
      const facts = { action, extra, about, before, failure, said }
      outcome = outcomeOf({ ...facts, after })
      setLast(key, { ...facts, outcome, onDone })
      if (isThere(outcome)) onDone?.()
    })
    // Said like everything else: who pressed it has to know.
    if (!begun) setLast(key, { ...nothing, outcome })
    return outcome
  }

  // A later reading can still show what no answer came for.
  const isLate = last?.outcome.became === 'unsure' && latest !== last.before
  const outcome = isLate
    ? outcomeOf({ ...last, after: latest })
    : (last?.outcome ?? null)
  const settled = isLate && outcome?.became === 'done' ? last : null
  useEffect(() => {
    if (!settled) return
    setLast(key, {
      ...settled,
      outcome: outcomeOf({ ...settled, after: latest }),
    })
    // Neither the dialog nor the box may offer it once more.
    settled.onDone?.()
    setQuestion(null)
  }, [settled, key, latest])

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
    outcome,
    dismiss: () => setLast(key, null),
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
