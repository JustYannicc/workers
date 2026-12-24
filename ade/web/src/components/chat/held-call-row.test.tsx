// @vitest-environment jsdom

import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { FunctionCallCard } from '@/components/function-call/FunctionCallCard'
import { translateTurnSource } from '@/lib/backend/translate'
import type { StreamEvent } from '@/lib/backend/types'
import {
  chatMentionViews,
  publishLiveMentionViews,
} from '@/lib/mentions/live-views'
import { setMentionSessionOpener } from '@/lib/mentions/open-session'
import type { PendingApprovalRecord } from '@/types/iii-agent-event'
import { heldCallRow } from './held-call-row'

vi.mock('@/lib/iii-client', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  getIiiClient: () => new Promise(() => {}),
}))

let host: HTMLElement
let root: Root
let stop: () => void

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  stop = setMentionSessionOpener(() => {})
  publishLiveMentionViews(
    'session',
    chatMentionViews([
      { id: 'parent', title: 'Ship the release' },
      { id: 'child', title: 'Check the links' },
    ]),
  )
  host = document.body.appendChild(document.createElement('div'))
  root = createRoot(host)
})
afterEach(async () => {
  await act(async () => root.unmount())
  host.remove()
  stop()
  publishLiveMentionViews('session', new Map())
  vi.unstubAllGlobals()
})

/** The approval prompt of the child's held call, as `openChat` shows it. */
async function prompt(
  openChat: string,
  record: Partial<PendingApprovalRecord> = {},
) {
  const [event] = translateTurnSource({
    kind: 'approval-created',
    record: {
      function_call_id: 'fc',
      function_id: 'harness::stop',
      session_id: 'child',
      turn_id: 't',
      arguments_excerpt: { session_id: 'child' },
      pending_at: 0,
      expires_at: 1,
      ...record,
    },
  })
  const row = heldCallRow(
    event as Extract<StreamEvent, { kind: 'fcall-start' }>,
    openChat,
    'm1',
  )
  await act(async () => root.render(<FunctionCallCard message={row} />))
  return host.querySelector('.chat-tool-row__title')?.textContent
}

describe("the approval prompt of a sub-agent's held call", () => {
  it('names the sub-agent in its parent, not "this chat"', async () => {
    expect(await prompt('parent')).toBe('Stop Check the links')
    expect(host.innerHTML).not.toContain('this chat')
  })

  it('names the parent when the call is on the parent', async () => {
    const arguments_excerpt = { session_id: 'parent', message: 'Done' }
    expect(
      await prompt('parent', {
        function_id: 'harness::send',
        arguments_excerpt,
      }),
    ).toBe('Send to Ship the release')
  })

  it('says "this chat" only in the chat that made it', async () => {
    expect(await prompt('child')).toBe('Stop this chat')
  })

  it('does not look here for a chat of another machine', async () => {
    const title = await prompt('parent', {
      namespace: 'laptop',
      implicit_namespace: 'default',
    })
    expect(title).toBe('Stop a chat')
    expect(host.querySelector('[data-chat-gone], [data-chat-name]')).toBeNull()
  })
})
