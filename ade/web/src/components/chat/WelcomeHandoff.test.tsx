// @vitest-environment jsdom
import { act, createRef } from 'react'
import { createRoot } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { EmptyState } from './EmptyState'
import { WelcomeHandoff } from './WelcomeHandoff'

const animate = HTMLElement.prototype.animate
beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
})
afterEach(() => {
  vi.unstubAllGlobals()
  HTMLElement.prototype.animate = animate
  document.body.innerHTML = ''
})

/** The composer's foot stands at 300 in the welcome, at 700 after it. */
function setup() {
  const host = document.createElement('div')
  document.body.append(host)
  const root = createRoot(host)
  const body = createRef<HTMLDivElement>()
  const animate = vi.fn()
  const draw = (state: { welcome: boolean; sent: boolean; draft: boolean }) =>
    act(() =>
      root.render(
        <div ref={body}>
          <WelcomeHandoff bodyRef={body} conversationId="c" {...state} />
          <footer
            ref={(node) => {
              if (!node) return
              node.animate = animate
              node.getBoundingClientRect = () =>
                ({ top: node.dataset.welcome ? 300 : 700 }) as DOMRect
            }}
            data-welcome={state.welcome || undefined}
          />
        </div>,
      ),
    )
  return { animate, draw }
}

it('glides once when the draft becomes a session, before its message shows', () => {
  const { animate, draw } = setup()
  draw({ welcome: true, sent: false, draft: true })
  draw({ welcome: false, sent: false, draft: false })
  expect(animate).toHaveBeenCalledTimes(1)
  expect(animate.mock.calls[0][0][0]).toEqual({
    transform: 'translateY(-400px)',
  })
  draw({ welcome: false, sent: true, draft: false })
  expect(animate).toHaveBeenCalledTimes(1)
})

it('stays put when the welcome ends for another reason', () => {
  const { animate, draw } = setup()
  draw({ welcome: true, sent: false, draft: true })
  draw({ welcome: false, sent: false, draft: true })
  expect(animate).not.toHaveBeenCalled()
})

it('the greeting that fades away brings no second picture along', async () => {
  HTMLElement.prototype.animate = vi.fn(
    () => new EventTarget() as unknown as Animation,
  )
  const bodyRef = createRef<HTMLDivElement>()
  const chat = (welcome: boolean) => (
    <div ref={bodyRef} data-welcome={welcome || undefined}>
      <WelcomeHandoff
        bodyRef={bodyRef}
        welcome={welcome}
        sent={!welcome}
        draft={welcome}
        conversationId="c1"
      />
      {welcome ? <EmptyState variant="ready" /> : null}
      <footer />
    </div>
  )
  const root = createRoot(document.createElement('div'))
  await act(async () => root.render(chat(true)))
  const greeting = () => bodyRef.current?.querySelector('.chat-welcome-heading')
  expect(greeting()?.classList).toContain('chat-picture-ground')

  await act(async () => root.render(chat(false)))
  expect(greeting()?.getAttribute('aria-hidden')).toBe('true')
  expect(greeting()?.classList).not.toContain('chat-picture-ground')
  await act(async () => root.unmount())
})
