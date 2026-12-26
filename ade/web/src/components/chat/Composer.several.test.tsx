// @vitest-environment jsdom
import { act } from 'react'
import { createRoot } from 'react-dom/client'
import { afterEach, expect, it, vi } from 'vitest'
import { emptyConversation } from '@/hooks/use-conversations'
import { askSeveral } from '@/lib/several-models'
import type { BackgroundDeps } from '@/lib/start-in-background'
import type { Attachment } from '@/types/chat'
import { Composer } from './Composer'

afterEach(() => {
  document.body.innerHTML = ''
})

it('has the message back once, with its file, when several can’t start', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  const file: Attachment = {
    id: 'f1',
    name: 'plan.txt',
    size: 4,
    type: 'text/plain',
    file: new File(['plan'], 'plan.txt', { type: 'text/plain' }),
  }
  // The chat's draft, as the page keeps it for this box.
  const draft: { text?: string; files?: Attachment[] } = {
    text: 'fix the build',
    files: [file],
  }
  const chats = {
    getDraftText: () => draft.text,
    setDraftText: (_id: string, text: string) => {
      draft.text = text
    },
    getDraftAttachments: () => draft.files,
    setDraftAttachments: (_id: string, files: Attachment[]) => {
      draft.files = files
    },
  }
  const chat = { ...emptyConversation('a::one', 'high'), noProject: true }
  const choice = { harness: 'iii', thinkingLevel: 'high' }
  const root = createRoot(
    document.body.appendChild(document.createElement('div')),
  )
  await act(async () =>
    root.render(
      <Composer
        model="a::one"
        modelOptions={[]}
        permissionMode="manual"
        thinkingLevel="default"
        onModelChange={vi.fn()}
        onThinkingLevelChange={vi.fn()}
        onPermissionModeChange={vi.fn()}
        initialText="fix the build"
        initialAttachments={[file]}
        onTextChange={(text) => {
          draft.text = text
        }}
        onAttachmentsChange={(files) => {
          draft.files = files
        }}
        onSubmit={(message) =>
          void askSeveral(
            message,
            chat,
            [
              { ...choice, model: 'a::one' },
              { ...choice, model: 'b::two' },
            ],
            () => true,
            { chats, keepsOptions: () => false } as unknown as BackgroundDeps,
          )
        }
      />,
    ),
  )
  await act(async () => {
    document
      .querySelector<HTMLElement>('[aria-label="send message"]')
      ?.click()
  })
  expect(draft.text).toBe('fix the build')
  expect(draft.files).toHaveLength(1)
  await act(async () => root.unmount())
})
