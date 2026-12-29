/**
 * Recordings.
 *
 * The app reads nothing out of one. It is stored with the message like every
 * file, and the harness decides what the model gets: the recording itself, a
 * transcript made on the engine's machine, or the note that names the file.
 * It writes that down as a `recording` entry, and the chip on the message
 * says it.
 */

import type { Attachment, Message } from '@/types/chat'
import { extensionOf } from './shared'

/** The harness's entry for one recording (`harness/src/recordings.rs`). */
export const RECORDING_CUSTOM_TYPE = 'recording'

export type ReachedAs = 'recording' | 'transcript' | 'none'

const LABELS: Record<ReachedAs, string> = {
  recording: 'Sent as a recording',
  transcript: 'Sent as a transcript',
  none: 'Not transcribed',
}

/** For a file that comes without a type, as from an archive. */
const AUDIO_EXTENSIONS = new Set([
  'm4a',
  'mp3',
  'wav',
  'ogg',
  'oga',
  'opus',
  'flac',
  'aac',
  'amr',
])

/**
 * The type a recording is kept under. One that came without gets it from its
 * name.
 */
export function audioType(file: Pick<File, 'name' | 'type'>): string {
  if (file.type.startsWith('audio/') || !isAudioAttachment(file)) {
    return file.type
  }
  const extension = extensionOf(file.name)
  const known: Record<string, string> = {
    m4a: 'audio/mp4',
    mp3: 'audio/mpeg',
    oga: 'audio/ogg',
    opus: 'audio/ogg',
  }
  return known[extension] ?? `audio/${extension}`
}

/** Whether an attachment is a recording. */
export function isAudioAttachment(
  attachment: Pick<Attachment, 'name' | 'type'>,
): boolean {
  if (attachment.type.toLowerCase().startsWith('audio/')) return true
  // Some browsers and systems have one type for all of Ogg.
  const saysLittle = [
    '',
    'application/octet-stream',
    'application/ogg',
    'video/ogg',
  ]
  return (
    saysLittle.includes(attachment.type) &&
    AUDIO_EXTENSIONS.has(extensionOf(attachment.name))
  )
}

/** What the chip of a sent recording says after its name; none until known. */
export function reachedLabel(attachment: Attachment): string | undefined {
  return attachment.reachedAs && LABELS[attachment.reachedAs]
}

function isReachedAs(value: unknown): value is ReachedAs {
  return typeof value === 'string' && Object.hasOwn(LABELS, value)
}

/** `messages` with `data`, a `recording` entry's, on the chip of its file. */
export function markRecording(messages: Message[], data: unknown): Message[] {
  const { attachment_id: id, sent_as: reachedAs } = (data ?? {}) as {
    attachment_id?: unknown
    sent_as?: unknown
  }
  if (typeof id !== 'string' || !isReachedAs(reachedAs)) return messages
  const holds = (message: Message) =>
    message.role === 'user' &&
    message.attachments?.some((a) => a.attachmentId === id)
  if (!messages.some(holds)) return messages
  return messages.map((message) =>
    message.role === 'user' && holds(message)
      ? {
          ...message,
          attachments: message.attachments?.map((a) =>
            a.attachmentId === id ? { ...a, reachedAs } : a,
          ),
        }
      : message,
  )
}

/**
 * `next`, a message read again, with what the chips of `before` already say:
 * the message's own entry does not know it.
 */
export function keepReached<T extends Message>(
  next: T,
  before: Message | undefined,
): T {
  if (next.role !== 'user' || before?.role !== 'user') return next
  const known = new Map(
    before.attachments?.map((a) => [a.attachmentId, a.reachedAs]),
  )
  if (![...known.values()].some(Boolean)) return next
  return {
    ...next,
    attachments: next.attachments?.map((a) => {
      const reachedAs = a.reachedAs ?? known.get(a.attachmentId)
      return reachedAs ? { ...a, reachedAs } : a
    }),
  }
}
