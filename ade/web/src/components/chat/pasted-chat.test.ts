// @vitest-environment jsdom
import { expect, it } from 'vitest'
import {
  promptClipboardPayload,
  writePromptClipboard,
} from '@/lib/attachments/prompt-clipboard'
import { chatLink } from '@/lib/chat-link'
import { pastedChat } from './pasted-chat'

function clipboard(text: string, files: File[] = []): DataTransfer {
  const kept = new Map([['text/plain', text]])
  return {
    files,
    getData: (type: string) => kept.get(type) ?? '',
    setData: (type: string, value: string) => void kept.set(type, value),
  } as unknown as DataTransfer
}

it('names the chat of one link and nothing else', () => {
  expect(pastedChat(clipboard(` ${chatLink('s_1')}\n`))).toBe('s_1')
  expect(pastedChat(clipboard(`see ${chatLink('s_1')}`))).toBeNull()
  expect(pastedChat(clipboard(chatLink('s_1', 'e_1')))).toBeNull()
  expect(pastedChat(clipboard(''))).toBeNull()
  expect(pastedChat(null)).toBeNull()
})

it('leaves a link alone that brings files along', () => {
  const copied = clipboard(chatLink('s_1'))
  const payload = promptClipboardPayload(
    [
      {
        id: 'p',
        name: 'a.png',
        type: 'image/png',
        size: 1,
        dataUrl: 'data:image/png;base64,eA==',
      },
    ],
    undefined,
  )
  if (!payload) throw new Error('nothing to copy')
  writePromptClipboard(copied, payload)
  expect(pastedChat(copied)).toBeNull()
  const file = new File(['x'], 'a.png')
  expect(pastedChat(clipboard(chatLink('s_1'), [file]))).toBeNull()
})
