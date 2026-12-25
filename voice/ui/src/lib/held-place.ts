/**
 * The place in a chat's draft where a dictation goes: marked as it starts,
 * since the words come a while after and the person goes on meanwhile. The
 * console keeps it (`host.chat.holdPlace`); one without that call gets the
 * text at the end of the draft, as before.
 */

import type { DictationState } from './dictation'
import type { Around } from './fit'
import { deepActiveElement, editableTarget, isChatComposer } from './focus-target'

export interface DraftPlace {
  around(): Around
  /** False when the chat is gone: nothing was written. */
  insert(text: string, dictation?: { heard: string }): boolean
  release(): void
}

export interface PlaceCapableChat {
  holdPlace?(at?: { near?: Element | null }): DraftPlace | null
}

/** The mic that was pressed: its own chat is meant, not the one used last. */
let pressedMic: Element | null = null

export function setPressedMic(mic: EventTarget | null): void {
  pressedMic = typeof Element !== 'undefined' && mic instanceof Element ? mic : null
}

interface Dictating {
  getState(): Pick<DictationState, 'status'>
  subscribe(listener: () => void): () => void
}

const isOver = ({ status }: Pick<DictationState, 'status'>) => status === 'idle' || status === 'error'

/** Holds the place of the dictation that runs. */
export function followDictation(controller: Dictating, chat: PlaceCapableChat | undefined) {
  let place: DraftPlace | null = null
  let over = isOver(controller.getState())

  const drop = () => {
    place?.release()
    place = null
  }
  const off = controller.subscribe(() => {
    const was = over
    over = isOver(controller.getState())
    if (was === over) return
    if (over) {
      // Whoever takes the text does so before this; one thrown away has no taker.
      const ended = place
      setTimeout(() => {
        if (place === ended) drop()
      })
      return
    }
    drop()
    const field = editableTarget(deepActiveElement())
    // In the IDE or a search box the text is typed there.
    if (!field || isChatComposer(field)) place = chat?.holdPlace?.({ near: pressedMic }) ?? null
    pressedMic = null
  })

  return {
    /** The place, for the one who puts the text there. */
    take(): DraftPlace | null {
      const taken = place
      place = null
      return taken
    },
    dispose() {
      off()
      drop()
    },
  }
}
