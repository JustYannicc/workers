import type { Editor } from '@tiptap/core'
import { afterAll, expect, vi } from 'vitest'
import { buildDocJson } from '@/lib/composer-editor/from-markdown'

/**
 * Runs a test written for the classic composer on the rich one: call this,
 * then import that test. One test file each, or their mocks and hooks mix.
 */
export function onRichComposer(): void {
  vi.doMock('../../../Composer', async () => {
    const { RichComposerFromProps } = await import('./props.fixture')
    return { Composer: RichComposerFromProps }
  })
  vi.doMock('@/lib/composer-choice', async (original) => ({
    ...(await original<object>()),
    useComposerChoice: () => 'rich',
  }))
  vi.doMock('../../../LexicalShell', async (original) => ({
    ...(await original<object>()),
    loadEditorText,
  }))
  // Proof that the mocks took: the classic composer draws no such editor.
  let drawn = false
  const seen = new MutationObserver(() => {
    drawn ||= document.querySelector('.composer-rich') !== null
  })
  seen.observe(document, { childList: true, subtree: true })
  afterAll(() => {
    seen.disconnect()
    expect(drawn).toBe(true)
  })
  // ProseMirror measures the caret; jsdom has no layout.
  const nowhere = new DOMRect()
  for (const prototype of [Range.prototype, Element.prototype]) {
    Object.assign(prototype, {
      getClientRects: () => [nowhere],
      getBoundingClientRect: () => nowhere,
    })
  }
}

/** The classic tests write into Lexical through this; here it is the rich editor. */
function loadEditorText(_lexical: unknown, text: string): void {
  const dom = document.querySelector('[contenteditable="true"]')
  const { editor } = dom as unknown as { editor: Editor }
  editor.commands.setContent(buildDocJson(text), { emitUpdate: true })
  editor.commands.focus('end')
}
