import { type ComponentType, createContext, use } from 'react'
import { LOOKS } from '@/components/chat/model-picker/looks'
import type {
  OfferedLook,
  PickerPoint,
} from '@/components/chat/model-picker/looks/look'
import { useMediaQuery } from '@/hooks/use-media-query'
import { usePart } from '@/hooks/use-part-choices'
import { useWorkerLook, type WorkerLookState } from '@/hooks/use-worker-look'
import type { LookOffer, ModelPickerLookProps } from '@/types/injectable-ui'
import { clearPartMarks, readCodeLook } from './chat-parts'
import {
  createPartKind,
  type PartOffer,
  type PartView,
} from './parts/part-kind'

/** Which look draws the model picker: chosen and kept as the look of any part
 *  is (`parts/part-kind.ts`), the style's while the person chose none. */
export type PickerLookId = string

/** One of the console's own: it draws every part of the picker itself. */
interface OwnPickerLook extends PartOffer {
  picker: OfferedLook
}

/** A worker's: it places the console's pieces (`worker-look/`). */
type WorkerPickerLook = ReturnType<
  typeof readCodeLook<{ default: ComponentType<ModelPickerLookProps> }>
>
type OfferedPickerLook = OwnPickerLook | WorkerPickerLook

const ownOf = (
  offer: OfferedPickerLook | undefined,
): OfferedLook | undefined =>
  offer && 'picker' in offer ? offer.picker : undefined

/** As the entry has it: the console's own looks are `ade:NAME`. */
const keyOf = (look: PickerLookId) => `ade:${look}`

/** Beside another part's look of the same name. */
const markOf = (key: string) => `model-picker:${key}`

export const pickerLooks = createPartKind<OfferedPickerLook>({
  entry: 'console-model-picker',
  standard: keyOf(LOOKS[0]?.id ?? ''),
  // The person tries it again: what an earlier start left is forgotten.
  onChoose: (key) => clearPartMarks(markOf(key)),
})
for (const picker of LOOKS) {
  const { id, title, description, Preview } = picker
  pickerLooks.offer({ key: keyOf(id), title, description, Preview, picker })
}

/** Whether there is more to choose from than the console's own. */
export const hasWorkerPickers = ({
  offers,
  asked,
}: PartView<PartOffer>): boolean =>
  !asked.startsWith('ade:') || offers.some(({ path }) => path !== undefined)

/** What a worker offers, checked: throws at the call that got it wrong. */
export const readPickerLook = (
  offer: LookOffer<'model-picker'>,
  scope: string,
  path: string,
  readRevision?: () => string,
): WorkerPickerLook => readCodeLook(offer, scope, path, readRevision)

/** A module of the scope has new code: its looks load again. */
export function refreshPickerLooks(scope: string): void {
  const isMine = (offer: OfferedPickerLook): offer is WorkerPickerLook =>
    'load' in offer && offer.scope === scope
  if (!pickerLooks.view().offers.some(isMine)) return
  pickerLooks.update((offer) =>
    isMine(offer) ? { ...offer, revision: offer.readRevision() } : offer,
  )
}

export const choosePickerLook = (look: PickerLookId): void =>
  pickerLooks.choose(keyOf(look))

const IN_WORDS: Record<PickerPoint, string> = {
  harness: 'the harness',
  model: 'the model',
  effort: 'the effort',
  provider: 'who serves the model',
  payment: 'how it is paid for',
  limit: 'what is left of a limit',
  reason: 'why nothing can be chosen',
  'add-provider': 'adding a provider',
  star: 'the stars',
}

/** What the look that is drawn leaves out and the console's first one doesn't,
 *  in words. */
export function pickerLeavesOut(): string[] {
  const { offers, wanted } = pickerLooks.view()
  const look = ownOf(offers.find(({ key }) => key === wanted))
  if (!look) return []
  return (Object.keys(IN_WORDS) as PickerPoint[])
    .filter(
      (point) =>
        look.answers[point] === 'left out' &&
        LOOKS[0]?.answers[point] !== 'left out',
    )
    .map((point) => IN_WORDS[point])
}

/** One look whatever is chosen: for a preview, a story or a test. */
export const PickerLookContext = createContext<PickerLookId | null>(null)

export function usePickerLook(): PickerLookId {
  const one = use(PickerLookContext)
  const { offers, wanted } = usePart(pickerLooks)
  return one ?? ownOf(offers.find(({ key }) => key === wanted))?.id ?? ''
}

/** The look a worker brings, when one is chosen. */
export function useWorkerPicker(): WorkerLookState<ModelPickerLookProps> {
  const one = use(PickerLookContext)
  const look = useWorkerLook<ModelPickerLookProps>(pickerLooks, markOf)
  return one === null ? look : { is: 'own' }
}

/** As far as the console's sheets go (`BottomSheet`). */
const PHONE_QUERY = '(max-width: 767px)'

/** The chosen look of the console's own, for whoever draws a part of the
 *  picker. The first one stands in for a worker's that isn't there. */
export function useChosenLook(): OfferedLook {
  const isPhone = useMediaQuery(PHONE_QUERY)
  const chosen = usePickerLook()
  const look = LOOKS.find(({ id }) => id === chosen) ?? LOOKS[0]
  if (!look) throw new Error('the model picker has no look')
  return isPhone && look.look.phone
    ? { ...look, look: { ...look.look, ...look.look.phone } }
    : look
}
