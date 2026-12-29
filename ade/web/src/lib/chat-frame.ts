import { useEffect, useSyncExternalStore } from 'react'
import { plainWords } from '@/lib/chat-parts'
import { registerPageCommands } from '@/lib/page-commands'
import type { ChatFrameRegistration, PageCommand } from '@/types/injectable-ui'

/**
 * How the chat's pieces stand: a description the ADE reads into values of its
 * own and draws itself. The header, the conversation and the message box are
 * always there and in this order; a frame says where the side panel goes and
 * how wide the conversation may be.
 */
export interface ChatFrame {
  /** Where the side panel stands; `over` opens it over the chat when asked. */
  panel: 'beside' | 'below' | 'over'
  /** Left out: as wide as the person set it for every chat. */
  conversation?: 'comfortable' | 'wide' | 'full'
}

export interface OfferedFrame extends ChatFrame {
  key: string
  title: string
  description?: string
  /** The script it came from; none for the ADE's own. */
  path?: string
}

const PANELS = ['beside', 'below', 'over'] as const
const WIDTHS = ['comfortable', 'wide', 'full'] as const
const FIELDS = ['id', 'title', 'description', 'panel', 'conversation']

/** What the conversation keeps of the chat's height, whatever stands below
 *  it, and in lines, so that large text keeps as many. */
const CONVERSATION_MIN_SHARE = 0.4
const CONVERSATION_MIN_EM = 10
const PANEL_BELOW = { least: 160, share: 0.35, most: 320 }

function oneOf<T extends string>(
  value: unknown,
  names: readonly T[],
  field: string,
): T {
  const found = names.find((name) => name === value)
  if (found === undefined)
    throw new Error(
      `chat.registerFrame: ${field} is one of ${names.join(', ')}`,
    )
  return found
}

/** What a worker offers, checked: throws at the call that got it wrong. */
export function readChatFrame(
  registration: ChatFrameRegistration,
  scope: string,
  path: string,
): OfferedFrame {
  const raw = registration as unknown as Record<string, unknown>
  const unknown = Object.keys(raw).filter((field) => !FIELDS.includes(field))
  if (unknown.length > 0)
    throw new Error(
      `chat.registerFrame: ${unknown[0]} is no field; there are ${FIELDS.join(', ')}`,
    )
  if (typeof raw.id !== 'string' || !/^[a-z][a-z0-9-]{0,63}$/.test(raw.id))
    throw new Error('chat.registerFrame: a kebab-case id is required')
  const title = typeof raw.title === 'string' ? plainWords(raw.title, 60) : ''
  if (title === '') throw new Error('chat.registerFrame: a title is required')
  const panel = oneOf(raw.panel ?? 'beside', PANELS, 'panel')
  return {
    key: `${scope}/${raw.id}`,
    title,
    description:
      typeof raw.description === 'string'
        ? plainWords(raw.description, 120)
        : undefined,
    path,
    panel,
    conversation:
      raw.conversation === undefined
        ? undefined
        : oneOf(raw.conversation, WIDTHS, 'conversation'),
  }
}

/** The chat as it was. */
export const OWN_FRAME: OfferedFrame = {
  key: 'own/beside',
  title: "The ADE's own",
  panel: 'beside',
}

/** The frames that are always there. */
export const OWN_FRAMES: readonly OfferedFrame[] = [
  OWN_FRAME,
  {
    key: 'own/below',
    title: 'Panel below',
    description: 'The conversation over the full width, the panel under it.',
    panel: 'below',
    conversation: 'full',
  },
  {
    key: 'own/reading',
    title: 'Only the conversation',
    description: 'The panel opens over the chat when you ask for it.',
    panel: 'over',
  },
]

export interface Room {
  /** Of the whole chat, in px. */
  height: number
  /** What its header and its message box take. */
  taken: number
  /** The size of the text. */
  em: number
}

/**
 * How high a panel below the conversation may be just now, or null when the
 * conversation needs the room: then it opens over the chat. Asked again for
 * every size of the window, of the text and of the message box.
 */
export function panelBelowHeight({ height, taken, em }: Room): number | null {
  const conversation = Math.max(
    height * CONVERSATION_MIN_SHARE,
    CONVERSATION_MIN_EM * em,
  )
  const left = Math.floor(height - taken - conversation)
  if (left < PANEL_BELOW.least) return null
  const wanted = Math.round(height * PANEL_BELOW.share)
  return Math.min(
    left,
    Math.max(PANEL_BELOW.least, Math.min(PANEL_BELOW.most, wanted)),
  )
}

const KEY = 'iii-chat-frame'
const listeners = new Set<() => void>()
let offered: readonly OfferedFrame[] = OWN_FRAMES
let registrations: readonly OfferedFrame[] = []
/** The choice of this visit, only where the browser keeps nothing. */
let unsaved: string | null = null

function emit(): void {
  for (const listener of [...listeners]) listener()
}

export function offerChatFrame(frame: OfferedFrame): () => void {
  const set = (next: readonly OfferedFrame[]) => {
    registrations = next
    offered = [
      ...OWN_FRAMES,
      ...new Map(next.map((entry) => [entry.key, entry])).values(),
    ]
    emit()
  }
  set([...registrations, frame])
  return () => set(registrations.filter((entry) => entry !== frame))
}

function subscribe(listener: () => void): () => void {
  const onStorage = (event: StorageEvent) => {
    if (event.key === KEY || event.key === null) listener()
  }
  listeners.add(listener)
  window.addEventListener('storage', onStorage)
  return () => {
    listeners.delete(listener)
    window.removeEventListener('storage', onStorage)
  }
}

export function chosenChatFrame(): string {
  try {
    return unsaved ?? localStorage.getItem(KEY) ?? OWN_FRAME.key
  } catch {
    return unsaved ?? OWN_FRAME.key
  }
}

export function chooseChatFrame(key: string): void {
  try {
    if (key === OWN_FRAME.key) localStorage.removeItem(KEY)
    else localStorage.setItem(KEY, key)
    unsaved = null
  } catch {
    unsaved = key
  }
  emit()
}

export function useChatFrames(): readonly OfferedFrame[] {
  return useSyncExternalStore(
    subscribe,
    () => offered,
    () => OWN_FRAMES,
  )
}

export function useChosenChatFrame(): string {
  return useSyncExternalStore(subscribe, chosenChatFrame, () => OWN_FRAME.key)
}

/** The chosen frame, or the ADE's own while that one isn't there. */
export function useChatFrame(): OfferedFrame {
  const chosen = useChosenChatFrame()
  return useChatFrames().find((frame) => frame.key === chosen) ?? OWN_FRAME
}

export function chatFrameCommands(
  frames: readonly OfferedFrame[],
): PageCommand[] {
  return frames.map((frame) => ({
    id: `chat-frame-${frame.key}`,
    title: `Chat layout: ${frame.title}`,
    detail: frame.path ? `From ${frame.path}` : frame.description,
    keywords: ['frame', 'panel', 'side', 'arrange', 'width'],
    enabled: () => chosenChatFrame() !== frame.key,
    run: () => chooseChatFrame(frame.key),
  }))
}

/** The palette's rows, there whatever the chat looks like. Mounted by `App`. */
export function useChatFrameCommands(): void {
  const frames = useChatFrames()
  useEffect(
    () =>
      registerPageCommands({
        pageId: 'chat-layout',
        pageTitle: 'Chat',
        source: 'worker',
        commands: chatFrameCommands(frames),
      }),
    [frames],
  )
}
