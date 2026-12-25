import type { ItemText, OnLines, Person, Talk, TalkReply } from '../types'
import { ago } from './basics.ts'

export const text = (value: string, base_url?: string): ItemText => ({
  markup: 'markdown',
  value,
  ...(base_url ? { base_url } : {}),
})

let last = 9_000
/** The next number for something somebody writes, here or on the page. */
export const nextNumber = () => {
  last += 1
  return last
}

type More = Partial<Omit<Talk, 'body'>>
const entry = (
  kind: Talk['kind'],
  id: string,
  who: Person,
  minutes: number,
  more: More & Pick<Talk, 'body'>,
): Talk => ({ id: `${kind}:${id}`, kind, who, at: ago(minutes), ...more })

export const comment = (
  who: Person,
  minutes: number,
  body: string,
  more: More = {},
) =>
  entry('comment', `${nextNumber()}`, who, minutes, {
    body: text(body),
    ...more,
  })

export const review = (
  who: Person,
  minutes: number,
  name: 'approved' | 'changes_requested' | 'commented' | 'dismissed',
  body?: string,
) =>
  entry('review', `${nextNumber()}`, who, minutes, {
    name,
    ...(body ? { body: text(body) } : {}),
  })

export const event = (who: Person, minutes: number, name: string) =>
  entry('event', `${nextNumber()}`, who, minutes, { name })

/** `name` is the first line of its message. */
export const commit = (
  who: Person,
  minutes: number,
  sha: string,
  name: string,
) => entry('commit', sha, who, minutes, { name, sha })

export const reply = (
  who: Person,
  minutes: number,
  body: string,
  more: Partial<TalkReply> = {},
): TalkReply => ({
  id: `comment:${nextNumber()}`,
  at: ago(minutes),
  who,
  body: text(body),
  ...more,
})

export const thread = (
  who: Person,
  minutes: number,
  on: OnLines,
  body: string,
  more: More = {},
) =>
  entry('thread', `${nextNumber()}`, who, minutes, {
    body: text(body),
    on,
    resolved: false,
    replies: [],
    ...more,
  })
