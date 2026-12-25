import { createContext, type ReactNode, use, useRef, useState } from 'react'
import { runAction } from '../data/calls'
import type { ItemAction, ItemAnswer } from '../types'
import { ActionDialog } from './ActionDialog'
import { opensDialog } from './allowed-actions'
import { draftsKey } from './files/review-drafts'
import { type Outcome, outcomeOf } from './outcome'

export type Extra = Record<string, unknown>

interface Done {
  action: ItemAction
  extra: Extra
  about?: string
  before: ItemAnswer
  failure: unknown
  outcome: Outcome
}

export interface Question {
  action: ItemAction
  /** Filled in already, for example with a comment that was begun. */
  filled: Extra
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
  run: (action: ItemAction, extra?: Extra, about?: string) => Promise<Outcome>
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
  const [busy, setBusy] = useState<ItemAction | null>(null)
  const [done, setDone] = useState<Done | null>(null)
  const [question, setQuestion] = useState<Question | null>(null)
  const running = useRef(false)

  const run: ItemActions['run'] = async (action, extra = {}, about) => {
    if (running.current)
      return {
        became: 'refused',
        text: 'Something else is still being done. Nothing was sent.',
      }
    running.current = true
    setBusy(action)
    setDone(null)
    const before = latest
    let failure: unknown = null
    try {
      await runAction(action, extra)
    } catch (error) {
      failure = error ?? new Error('No answer came.')
    }
    const after = await readAgain()
    const facts = { action, extra, about, before, failure }
    const outcome = outcomeOf({ ...facts, after })
    setDone({ ...facts, outcome })
    setBusy(null)
    running.current = false
    return outcome
  }

  // A later reading can still show what no answer came for.
  const outcome =
    done?.outcome.became === 'unsure' && latest !== done.before
      ? outcomeOf({ ...done, after: latest })
      : (done?.outcome ?? null)

  const ask = (next: Question) => {
    setDone(null)
    setQuestion(next)
  }
  const value: ItemActions = {
    worker,
    answer,
    service,
    drafts: draftsKey(worker, answer.item.id),
    moved,
    busy,
    outcome,
    dismiss: () => setDone(null),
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
