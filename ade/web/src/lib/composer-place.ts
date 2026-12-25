/**
 * A place in a chat's draft that text will go to later: dictation marks the
 * caret when it starts and has its words a while after. Until then the place
 * moves with every edit, and outlives the editor it was marked in: when the
 * chat leaves the screen it is an offset in the saved draft, and the chat's
 * next editor takes it over.
 *
 * Which chat it is for is decided when the place is marked, never when the
 * text comes.
 */

import { composerTarget, requestComposerFocus } from './composer-insert'

export interface PlaceAround {
  before: string
  after: string
  /** In a code block. */
  code: boolean
}

/** The text was spoken; `heard` is what the recogniser wrote. */
export interface Dictation {
  heard: string
}

/** What `host.chat.holdPlace` answers. */
export interface ComposerPlace {
  around(): PlaceAround
  /** As one undo step, once. False when the chat is gone: nothing was written. */
  insert(text: string, dictation?: Dictation): boolean
  release(): void
}

/** A stretch of the saved draft; empty for a caret. */
export interface SavedRange {
  text: string
  from: number
  to: number
}

/** A place in an editor on screen. */
export interface EditorPlace {
  around(): PlaceAround
  insert(text: string, dictation?: Dictation): void
  saved(): SavedRange
  release(): void
}

/** An editor that can keep places. */
export interface PlaceKeeper {
  chatId?: string
  element(): Element | null
  /** At the caret or selection. Null while there is no editor. */
  hold(): EditorPlace | null
  holdAt(range: SavedRange): EditorPlace | null
  /** The queued message in the editor; null for the person's own draft. */
  subject(): string | null
}

/** The drafts of chats that are not on screen. */
export interface StoredDrafts {
  /** Null when there is no such chat any more. */
  text(chatId: string): string | null
  places(chatId: string): ReadonlyMap<string, number> | undefined
  write(
    chatId: string,
    text: string,
    places?: ReadonlyMap<string, number>,
  ): void
}

interface Held {
  chatId?: string
  keeper: PlaceKeeper | null
  here: EditorPlace | null
  saved: SavedRange | null
  /** What was in the editor: the place is in that, not in the next thing. */
  subject: string | null
  /** Text that came while a queued message was in its editor. */
  waiting: { text: string; dictation?: Dictation } | null
}

const keepers = new Map<string, PlaceKeeper>()
const held = new Set<Held>()
let drafts: StoredDrafts | null = null

export function connectStoredDrafts(next: StoredDrafts): () => void {
  drafts = next
  return () => {
    if (drafts === next) drafts = null
  }
}

function takeOver(place: Held, keeper: PlaceKeeper): boolean {
  if (!place.saved || place.chatId !== keeper.chatId) return false
  place.here = keeper.holdAt(place.saved)
  if (!place.here) return false
  place.keeper = keeper
  place.saved = null
  return true
}

/** An editor is on screen; returns its removal. */
export function registerPlaceKeeper(
  composerId: string,
  keeper: PlaceKeeper,
): () => void {
  keepers.set(composerId, keeper)
  for (const place of held) {
    if (!place.here && keeper.chatId !== undefined) takeOver(place, keeper)
  }
  return () => {
    if (keepers.get(composerId) === keeper) keepers.delete(composerId)
    for (const place of [...held]) {
      if (place.keeper !== keeper) continue
      // A queued message in the editor is not the draft: that one is stored.
      const own = place.subject === null && keeper.subject() === null
      place.saved = own ? (place.here?.saved() ?? null) : null
      place.subject = null
      place.here?.release()
      place.here = null
      place.keeper = null
      if (place.waiting) {
        held.delete(place)
        writeStored(place, place.waiting.text)
      }
    }
  }
}

/** The editor holds the person's own draft again: write what waited for it. */
export function flushPlaces(composerId: string): void {
  const keeper = keepers.get(composerId)
  if (!keeper || keeper.subject() !== null) return
  for (const place of [...held]) {
    if (place.keeper !== keeper || !place.waiting) continue
    const { text, dictation } = place.waiting
    held.delete(place)
    place.here?.insert(text, dictation)
    place.here?.release()
  }
}

/** The stored draft, and where in it the place is. */
function storedPlace(place: Held): SavedRange | null {
  const text =
    place.chatId === undefined ? null : (drafts?.text(place.chatId) ?? null)
  if (text === null) return null
  const { saved } = place
  // Somebody else wrote the draft meanwhile: behind all of it.
  if (!saved || !text.startsWith(saved.text)) {
    return { text, from: text.length, to: text.length }
  }
  return { text, from: saved.from, to: saved.to }
}

function writeStored(place: Held, words: string): boolean {
  const at = storedPlace(place)
  if (!at || place.chatId === undefined || !drafts) return false
  const { text, from, to } = at
  const moved = [...(drafts.places(place.chatId) ?? [])].map(
    ([id, offset]): [string, number] => [
      id,
      offset <= from
        ? offset
        : Math.max(offset - (to - from), from) + words.length,
    ],
  )
  drafts.write(
    place.chatId,
    text.slice(0, from) + words + text.slice(to),
    moved.length > 0 ? new Map(moved) : undefined,
  )
  return true
}

/** The composer drawn with `near`, not another chat's beside it. */
function keeperBeside(near: Element): string | null {
  for (let at: Element | null = near; at; at = at.parentElement) {
    for (const [id, keeper] of keepers) {
      const element = keeper.element()
      if (element && at.contains(element)) return id
    }
  }
  return null
}

function focused(): Element | null {
  let active = document.activeElement
  while (active?.shadowRoot?.activeElement)
    active = active.shadowRoot.activeElement
  return active
}

function keeperInFocus(): string | null {
  const active = focused()
  for (const [id, keeper] of keepers) {
    if (active && keeper.element()?.contains(active)) return id
  }
  return null
}

/** The person is in a text field that is not `box`, and stays there. */
export function typesOutside(box: Element | null): boolean {
  const field = focused()?.closest(
    'input, textarea, select, [contenteditable="true"], [role="textbox"]',
  )
  return field != null && !box?.contains(field)
}

/**
 * Mark the caret (or selection) of the composer `near` belongs to, else of
 * the one the person is in, else of the one used last. Null when none can.
 */
export function holdComposerPlace(near?: Element | null): ComposerPlace | null {
  const id =
    (near ? keeperBeside(near) : null) ?? keeperInFocus() ?? composerTarget()
  const keeper = id === null ? undefined : keepers.get(id)
  const here = keeper?.hold()
  if (!id || !keeper || !here) return null
  const place: Held = {
    chatId: keeper.chatId,
    keeper,
    here,
    saved: null,
    subject: keeper.subject(),
    waiting: null,
  }
  held.add(place)

  const release = () => {
    if (!held.delete(place)) return
    place.here?.release()
  }
  /** The chat's editor, if it is on screen and can be written to. */
  const onScreen = (): 'yes' | 'no' | 'not yet' => {
    if (place.here) return 'yes'
    const again = [...keepers.values()].filter(
      ({ chatId }) => chatId !== undefined && chatId === place.chatId,
    )
    if (again.length === 0) return 'no'
    return again.some((each) => takeOver(place, each)) ? 'yes' : 'not yet'
  }

  /** Another thing is in the editor than the place was marked in. */
  const covered = (): boolean => {
    const now = place.keeper?.subject() ?? null
    // The queued message it was in is gone, so the draft gets the words.
    if (place.subject !== now) place.subject = null
    return place.subject !== now
  }

  return {
    around() {
      if (onScreen() === 'yes') {
        // Below a queued message there is an empty draft: it opens from no other.
        return covered() || !place.here
          ? { before: '', after: '', code: false }
          : place.here.around()
      }
      const at = storedPlace(place)
      const before = at?.text.slice(0, at.from) ?? ''
      return {
        before,
        after: at?.text.slice(at.to) ?? '',
        code: (before.match(/^[ \t]*(```|~~~)/gm)?.length ?? 0) % 2 === 1,
      }
    },
    insert(text, dictation) {
      if (!held.has(place) || place.waiting) return false
      const there = onScreen()
      if (there === 'yes') {
        if (covered()) {
          place.waiting = { text, ...(dictation ? { dictation } : {}) }
          return true
        }
        place.here?.insert(text, dictation)
        const at = [...keepers].find(([, each]) => each === place.keeper)?.[0]
        // Who writes in another field by now goes on writing there.
        const box = place.keeper?.element() ?? null
        if (at !== undefined && !typesOutside(box)) requestComposerFocus(at)
        release()
        return true
      }
      const written = there === 'no' && writeStored(place, text)
      release()
      return written
    },
    // Text that waits for its editor is delivered, not given up.
    release: () => {
      if (!place.waiting) release()
    },
  }
}
