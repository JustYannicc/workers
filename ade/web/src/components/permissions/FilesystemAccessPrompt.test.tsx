// @vitest-environment jsdom
import { act } from 'react'
import { createRoot } from 'react-dom/client'
import { renderToStaticMarkup } from 'react-dom/server'
import { describe, expect, it, vi } from 'vitest'
import { FilesystemAccessPrompt } from './FilesystemAccessPrompt'

const html = (onceOnly?: boolean) =>
  renderToStaticMarkup(
    <FilesystemAccessPrompt
      requestedRoot="/x"
      namespace="laptop"
      onceOnly={onceOnly}
      onResolve={() => {}}
    />,
  )

describe('FilesystemAccessPrompt', () => {
  it('offers every duration by default', () => {
    expect(html()).toContain('allow this session')
    expect(html()).toContain('always allow…')
  })

  it('offers only allow once and deny with onceOnly', () => {
    const out = html(true)
    expect(out).toContain('allow once')
    expect(out).toContain('deny')
    expect(out).not.toContain('allow this session')
    expect(out).not.toContain('always allow…')
    expect(out).toContain('lasts one call')
  })

  it('closes the question about always once it is answered elsewhere', async () => {
    vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
    const container = document.body.appendChild(document.createElement('div'))
    const root = createRoot(container)
    const show = (href?: string) =>
      act(() =>
        root.render(
          <FilesystemAccessPrompt
            requestedRoot="/x"
            answerAt={href ? { name: 'Desk', href } : undefined}
            onResolve={() => {}}
          />,
        ),
      )
    const dialog = () => document.querySelector('[role$="dialog"][data-open]')
    await show()
    const always = [...container.querySelectorAll('button')].find(
      (button) => button.textContent === 'always allow…',
    )
    await act(() => always?.click())
    expect(dialog()?.textContent).toContain('Always allow this folder?')
    await show('https://desk.example.com/')
    expect(dialog()).toBeNull()
    await show()
    expect(dialog()).toBeNull()
    await act(() => root.unmount())
    container.remove()
    vi.unstubAllGlobals()
  })
})
