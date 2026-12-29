import { describe, expect, it } from 'vitest'
import {
  applyEntryUpsert,
  transcriptToMessages,
} from '@/lib/sessions/entry-mapper'
import type { TranscriptItem } from '@/lib/sessions/types'
import type { Attachment, Message } from '@/types/chat'
import { audioType, isAudioAttachment, reachedLabel } from './audio'
import { classifyAttachment, expandAttachments } from './index'

function attachment(name: string, type: string, attachmentId?: string) {
  const file = new File(['bytes'], name, { type })
  return { id: name, name, size: 5, type, file, attachmentId } as Attachment
}

const message: TranscriptItem = {
  entry_id: 'e_1',
  message: {
    role: 'user',
    timestamp: 1,
    content: [
      { type: 'text', text: 'hear this' },
      {
        type: 'file',
        attachment_id: 'a_1',
        name: 'memo.m4a',
        mime: 'audio/mp4',
        size: 5,
      },
      {
        type: 'file',
        attachment_id: 'a_2',
        name: 'memo-2.m4a',
        mime: 'audio/mp4',
        size: 5,
      },
    ],
  },
} as TranscriptItem

const entry = (id: string, attachment_id: unknown, sent_as: unknown) =>
  ({
    entry_id: id,
    custom: { custom_type: 'recording', data: { attachment_id, sent_as } },
  }) as TranscriptItem

const labels = (messages: Message[]) =>
  messages.map((m) =>
    m.role === 'user' ? m.attachments?.map(reachedLabel) : m.role,
  )

describe('a recording', () => {
  it('is known by its type, or by its name when the type says nothing', () => {
    expect(isAudioAttachment(attachment('a', 'audio/x-m4a'))).toBe(true)
    expect(isAudioAttachment(attachment('memo.MP3', ''))).toBe(true)
    expect(isAudioAttachment(attachment('memo.mp3', 'text/plain'))).toBe(false)
    expect(classifyAttachment(attachment('a.wav', 'audio/wav'))).toBe('audio')
  })

  it('adds no words of the app once it is stored, and says so when it is not', async () => {
    const stored = attachment('memo.wav', 'audio/wav', 'a_1')
    expect(await expandAttachments([stored])).toEqual({
      blocks: [],
      images: [],
      read: [],
      failures: [],
    })
    const lost = await expandAttachments([attachment('memo.wav', 'audio/wav')])
    expect(lost.failures).toHaveLength(1)
    expect(lost.blocks).toHaveLength(1)
  })

  it('says on its own chip how it reached the model', () => {
    const read = transcriptToMessages([
      message,
      entry('e_2', 'a_1', 'recording'),
      entry('e_3', 'a_2', 'none'),
    ])
    expect(labels(read)).toEqual([['Sent as a recording', 'Not transcribed']])
    // the last word counts, and the message read again keeps it
    const later = applyEntryUpsert(read, entry('e_4', 'a_1', 'transcript'))
    const again = applyEntryUpsert(later, message)
    expect(labels(again)).toEqual([['Sent as a transcript', 'Not transcribed']])
  })

  it('draws nothing for an entry it cannot place or read', () => {
    const read = transcriptToMessages([message])
    for (const odd of [
      entry('e_2', 'a_9', 'recording'),
      entry('e_2', 'a_1', 'toString'),
      entry('e_2', 7, 'none'),
    ]) {
      expect(labels(applyEntryUpsert(read, odd))).toEqual([
        [undefined, undefined],
      ])
    }
  })
})

function recording(name = 'memo.m4a', type = 'audio/x-m4a'): Attachment {
  const file = new File(['sound'], name, { type })
  return { id: name, name, size: 5, type, file, attachmentId: `a_${name}` }
}

describe('isAudioAttachment', () => {
  it('goes by the type, and by the name only without one', () => {
    expect(isAudioAttachment(recording())).toBe(true)
    expect(isAudioAttachment({ name: 'note.OGG', type: '' })).toBe(true)
    expect(isAudioAttachment({ name: 'note.ogg', type: 'video/ogg' })).toBe(
      true,
    )
    expect(isAudioAttachment({ name: 'song.mp3', type: 'text/plain' })).toBe(
      false,
    )
    expect(isAudioAttachment({ name: 'film.webm', type: 'video/webm' })).toBe(
      false,
    )
    expect(classifyAttachment(recording())).toBe('audio')
    expect(classifyAttachment(recording('levels.csv', 'text/csv'))).toBe(
      'document',
    )
  })
})

describe('audioType', () => {
  it('gives a recording without a type the one of its name', () => {
    expect(audioType({ name: 'memo.M4A', type: '' })).toBe('audio/mp4')
    expect(audioType({ name: 'note.ogg', type: 'video/ogg' })).toBe('audio/ogg')
    expect(audioType({ name: 'memo.m4a', type: 'audio/x-m4a' })).toBe(
      'audio/x-m4a',
    )
    expect(audioType({ name: 'notes', type: '' })).toBe('')
  })
})
