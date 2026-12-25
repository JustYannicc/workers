import { useState } from 'react'
import { callWorker, problemOf } from '../data/calls'
import type { ItemAnswer, Problem, Talk } from '../types'

export interface TalkSoFar {
  talk: Talk[]
  /** Where the part before this one is. */
  earlier: string | null
}

/**
 * The newest part of a conversation after what was loaded before it. A new
 * comment pushes the oldest out of the newest part: it stays. When nothing
 * fits together any more there may be a gap, so it starts again.
 */
export function joinTalk(
  held: TalkSoFar,
  latest: Pick<ItemAnswer, 'talk' | 'earlier'>,
): TalkSoFar {
  const at = held.talk.findIndex(({ id }) => id === latest.talk[0]?.id)
  if (at <= 0) return { talk: latest.talk, earlier: latest.earlier ?? null }
  return {
    talk: [...held.talk.slice(0, at), ...latest.talk],
    earlier: held.earlier,
  }
}

export function putBefore(
  held: TalkSoFar,
  part: Pick<ItemAnswer, 'talk' | 'earlier'>,
): TalkSoFar {
  const known = new Set(held.talk.map(({ id }) => id))
  return {
    talk: [...part.talk.filter(({ id }) => !known.has(id)), ...held.talk],
    earlier: part.earlier ?? null,
  }
}

export interface EarlierTalk extends TalkSoFar {
  reading: boolean
  problem: Problem | null
  readEarlier: () => Promise<void>
}

/** The conversation in the service's order, longer at the front on request. */
export function useEarlierTalk(
  worker: string,
  answer: ItemAnswer | undefined,
): EarlierTalk {
  const [from, setFrom] = useState(answer)
  const [held, setHeld] = useState<TalkSoFar>({
    talk: answer?.talk ?? [],
    earlier: answer?.earlier ?? null,
  })
  const [reading, setReading] = useState(false)
  const [problem, setProblem] = useState<Problem | null>(null)
  if (answer && answer !== from) {
    setFrom(answer)
    setHeld(joinTalk(held, answer))
  }

  const readEarlier = async () => {
    if (!answer || !held.earlier || reading) return
    setReading(true)
    setProblem(null)
    try {
      const part = await callWorker<ItemAnswer>(worker, 'read', {
        id: answer.item.id,
        before: held.earlier,
      })
      setHeld((now) => putBefore(now, part))
    } catch (error) {
      setProblem(problemOf(error))
    }
    setReading(false)
  }
  return { ...held, reading, problem, readEarlier }
}
