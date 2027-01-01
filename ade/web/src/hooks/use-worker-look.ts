import {
  type ComponentType,
  useId,
  useLayoutEffect,
  useMemo,
  useState,
} from 'react'
import {
  type CodeLook,
  useLoadedLook,
} from '@/components/chat-parts/use-loaded-look'
import { usePart } from '@/hooks/use-part-choices'
import { markPartStarting, markPartThrew, partThrew } from '@/lib/chat-parts'
import type { PartKind, PartOffer } from '@/lib/parts/part-kind'

/** A worker's look among those of a part: its code comes once it is chosen. */
export type WorkersLook<P> = PartOffer & CodeLook<P> & { scope: string }

export type WorkerLookState<P> =
  /** One of the console's own is chosen. */
  | { is: 'own' }
  | { is: 'waiting' }
  | {
      is: 'drawn'
      scope: string
      Body: ComponentType<P>
      /** Its draw threw: the console's own takes its place. */
      onBroke: () => void
    }
  /** Chosen and not to be had: why, for the look that stands in. */
  | { is: 'away'; why: string; retry?: () => void }

/** The look a worker brings for a part, as far as it can be drawn. */
export function useWorkerLook<P extends object>(
  kind: PartKind<PartOffer | WorkersLook<P>>,
  /** Beside a look of the same name for another part. */
  markOf: (key: string) => string,
): WorkerLookState<P> {
  const { offers, wanted } = usePart(kind)
  const chosen = offers.find(({ key }) => key === wanted)
  const part = chosen && 'load' in chosen ? chosen : undefined
  const mark = markOf(wanted)
  const { state, retry } = useLoadedLook<P>(mark, part)
  const [broken, setBroken] = useState<unknown>()
  const Body = part && state.is === 'ready' ? state.Body : undefined
  // Of the code that is drawn: new code may be on its way already.
  const revision = state.is === 'ready' ? state.revision : undefined
  const isBroken =
    Body !== undefined && (Body === broken || partThrew(mark) === revision)
  const drawn = Body !== undefined && !isBroken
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

  if (wanted.startsWith('ade:') || (chosen && !part)) return { is: 'own' }
  if (part && Body && drawn)
    return {
      is: 'drawn',
      scope: part.scope,
      Body,
      onBroke: () => {
        if (revision !== undefined) markPartThrew(mark, revision)
        setBroken(() => Body)
      },
    }
  const name = chosen?.title ?? wanted
  const why = {
    waiting: null,
    late: part ? `${name} is still loading.` : `${name} isn't running.`,
    failed: `${name} couldn't be loaded.`,
    hung: `${name} didn't finish drawing last time.`,
    ready: `${name} stopped working.`,
  }[state.is]
  // Its worker just left: what was loaded goes with it, in the next draw.
  if (why === null || (state.is === 'ready' && !part)) return { is: 'waiting' }
  return {
    is: 'away',
    why,
    ...(part
      ? {
          retry: () => {
            setBroken(undefined)
            retry()
          },
        }
      : {}),
  }
}
