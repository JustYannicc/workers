import { useEffect } from 'react'
import { usePart } from '@/hooks/use-part-choices'
import { plainWords } from '@/lib/chat-parts'
import { registerPageCommands } from '@/lib/page-commands'
import { partEntries, readPartChoice } from '@/lib/part-entries'
import { partCommands } from '@/lib/parts/part-commands'
import { createPartKind, type PartOffer } from '@/lib/parts/part-kind'
import type { LookOffer, PageCommand } from '@/types/injectable-ui'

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

export interface OfferedFrame extends ChatFrame, PartOffer {}

const PANELS = ['beside', 'below', 'over'] as const
const WIDTHS = ['comfortable', 'wide', 'full'] as const
const FIELDS = ['id', 'title', 'description', 'look']
const LOOK_FIELDS = ['panel', 'conversation']

/** What the conversation keeps of the chat's height, whatever stands below
 *  it, and in lines of its text, so that large text keeps as many. */
const CONVERSATION_MIN_SHARE = 0.4
const CONVERSATION_MIN_LINES = 10
/** Of the conversation's text (conversation-design.css). */
const LINE = 1.7
const PANEL_BELOW = { least: 160, share: 0.35, most: 320 }
/** So much more room brings a panel back that had to give way. The message
 *  box is a little lower beside it: without this the two could take turns. */
const COME_BACK = 48

function oneOf<T extends string>(
  value: unknown,
  names: readonly T[],
  field: string,
): T {
  const found = names.find((name) => name === value)
  if (found === undefined)
    throw new Error(`looks.offer: ${field} is one of ${names.join(', ')}`)
  return found
}

/** Each field once, as it stands: its own, a plain value, none unknown. */
function plainFields(
  from: object,
  fields: readonly string[],
): Partial<Record<string, unknown>> {
  const raw: Partial<Record<string, unknown>> = Object.create(null)
  for (const field of Reflect.ownKeys(from)) {
    if (typeof field !== 'string' || !fields.includes(field))
      throw new Error(
        `looks.offer: ${String(field)} is no field; there are ${fields.join(', ')}`,
      )
    const own = Object.getOwnPropertyDescriptor(from, field)
    if (!own || !('value' in own))
      throw new Error(`looks.offer: ${field} is a plain value`)
    raw[field] = own.value
  }
  return raw
}

/** What a worker offers, checked: throws at the call that got it wrong. */
export function readChatFrame(
  offer: LookOffer<'chat-layout'>,
  scope: string,
  path: string,
): OfferedFrame {
  const raw = plainFields(offer, FIELDS)
  if (typeof raw.id !== 'string' || !/^[a-z][a-z0-9-]*$/.test(raw.id))
    throw new Error('looks.offer: a kebab-case id is required')
  const title = typeof raw.title === 'string' ? plainWords(raw.title, 60) : ''
  if (title === '') throw new Error('looks.offer: a title is required')
  if (typeof raw.look !== 'object' || raw.look === null)
    throw new Error('looks.offer: a look is required')
  const key = `${scope}/${raw.id}`
  if (readPartChoice(key) === null)
    throw new Error(`looks.offer: ${key} can't be kept as a choice`)
  const look = plainFields(raw.look, LOOK_FIELDS)
  const panel = oneOf(look.panel ?? 'beside', PANELS, 'panel')
  const conversation =
    look.conversation === undefined
      ? undefined
      : oneOf(look.conversation, WIDTHS, 'conversation')
  return {
    key,
    title,
    description:
      typeof raw.description === 'string'
        ? plainWords(raw.description, 120)
        : undefined,
    path,
    // It has no code: what it says is all there is to it.
    revision: `${panel} ${conversation ?? ''}`,
    panel,
    conversation,
  }
}

/** The chat as it was. */
export const OWN_FRAME: OfferedFrame = {
  key: 'ade:beside',
  title: "The ADE's own",
  panel: 'beside',
}

/** The console's own, offered below as any other. */
export const OWN_FRAMES: readonly OfferedFrame[] = [
  OWN_FRAME,
  {
    key: 'ade:below',
    title: 'Panel below',
    description: 'The conversation over the full width, the panel under it.',
    panel: 'below',
    conversation: 'full',
  },
  {
    key: 'ade:reading',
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

export interface PanelBelowRoom {
  height: number
  /** What it may take when its content needs more, as a side chat does. */
  most: number
}

/**
 * How high a panel below the conversation may be just now, or null when the
 * conversation needs the room: then it opens over the chat. Asked again for
 * every size of the window, of the text, of the header and of the message box.
 */
export function panelBelowRoom(
  { height, taken, em }: Room,
  stands = true,
): PanelBelowRoom | null {
  const conversation = Math.max(
    height * CONVERSATION_MIN_SHARE,
    CONVERSATION_MIN_LINES * LINE * em,
  )
  const most = Math.floor(height - taken - conversation)
  if (most < PANEL_BELOW.least + (stands ? 0 : COME_BACK)) return null
  const wanted = Math.round(height * PANEL_BELOW.share)
  return {
    height: Math.min(
      most,
      Math.max(PANEL_BELOW.least, Math.min(PANEL_BELOW.most, wanted)),
    ),
    most,
  }
}

export const chatFrames = createPartKind<OfferedFrame>({
  entry: partEntries.chatLayout,
  standard: OWN_FRAME.key,
})
for (const frame of OWN_FRAMES) chatFrames.offer(frame)

/** The chosen frame, or the ADE's own while that one isn't there. */
export function useChatFrame(): OfferedFrame {
  const { offers, wanted } = usePart(chatFrames)
  return offers.find((frame) => frame.key === wanted) ?? OWN_FRAME
}

export const chatFrameCommands = (
  offers?: readonly PartOffer[],
): PageCommand[] =>
  partCommands(
    chatFrames,
    {
      id: 'chat-layout',
      label: 'Chat layout',
      detail: 'How a chat and its side panel stand',
      keywords: ['frame', 'panel', 'side', 'arrange', 'width'],
    },
    offers,
  )

/** The palette's rows, there whatever the chat looks like. Mounted by `App`. */
export function useChatFrameCommands(): void {
  const { offers } = usePart(chatFrames)
  useEffect(
    () =>
      registerPageCommands({
        pageId: 'chat-layout',
        pageTitle: 'Chat',
        source: 'worker',
        commands: chatFrameCommands(offers),
      }),
    [offers],
  )
}
