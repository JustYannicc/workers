import { createContext, use } from 'react'
import { LOOKS } from '@/components/chat/model-picker/looks'
import type {
  OfferedLook,
  PickerPoint,
} from '@/components/chat/model-picker/looks/look'
import { useMediaQuery } from '@/hooks/use-media-query'
import { usePart } from '@/hooks/use-part-choices'
import { partEntries } from './part-entries'
import { createPartKind, type PartOffer } from './parts/part-kind'

/** Which look draws the model picker: chosen and kept as the look of any part
 *  is (`parts/part-kind.ts`), the style's while the person chose none. */
export type PickerLookId = string

interface OfferedPickerLook extends PartOffer {
  picker: OfferedLook
}

/** As the entry has it: the console's own looks are `ade:NAME`. */
const keyOf = (look: PickerLookId) => `ade:${look}`

export const pickerLooks = createPartKind<OfferedPickerLook>({
  entry: partEntries.modelPicker,
  standard: keyOf(LOOKS[0]?.id ?? ''),
})
for (const picker of LOOKS) {
  const { id, title, description, Preview } = picker
  pickerLooks.offer({ key: keyOf(id), title, description, Preview, picker })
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
  const look = offers.find(({ key }) => key === wanted)?.picker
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
  return one ?? offers.find(({ key }) => key === wanted)?.picker.id ?? ''
}

/** As far as the console's sheets go (`BottomSheet`). */
const PHONE_QUERY = '(max-width: 767px)'

/** The chosen look itself, for whoever draws a part of the picker. */
export function useChosenLook(): OfferedLook {
  const isPhone = useMediaQuery(PHONE_QUERY)
  const chosen = usePickerLook()
  const look = LOOKS.find(({ id }) => id === chosen) ?? LOOKS[0]
  if (!look) throw new Error('the model picker has no look')
  return isPhone && look.look.phone
    ? { ...look, look: { ...look.look, ...look.look.phone } }
    : look
}
