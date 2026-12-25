import type { FunctionCallMessage, Host } from '@iii-dev/console-ui'
import { renderToStaticMarkup } from 'react-dom/server'
import { describe, expect, it, vi } from 'vitest'
import { renderApproval, Told } from './approval'

vi.mock('@iii-dev/console-ui', () => ({
  JsonHighlight: ({ code }: { code: string }) => <pre>{code}</pre>,
}))

const render = (functionId: string, pendingApproval = true) =>
  renderToStaticMarkup(
    <>
      {renderApproval({} as Host, {
        functionId,
        input: { session_id: 'b1', action: 'click', ref: 'n4' },
        pendingApproval,
      } as unknown as FunctionCallMessage)}
    </>,
  )

describe('a browser call that waits for a person', () => {
  it('says what "Approve always" covers for a click, and shows the arguments', () => {
    const html = render('browser::act')
    expect(html).toContain('every click and all typing in this chat, on every page, also Send and Buy.')
    expect(html).toContain('It ends when you delete this chat, or when the approval gate restarts.')
    expect(html).toContain('n4')
  })

  it('promises nothing lasting for what deletes', () => {
    for (const id of ['browser::clear-data', 'browser::clear-browser-data', 'browser::download::remove']) {
      expect(render(id)).toContain('may allow just this one call')
      expect(render(id)).not.toContain('It ends when')
    }
  })

  it("shows a marked control's sentence as the page's words, below what the click does", () => {
    const summary = 'Click “Delete” (button) on shop.example'
    const html = renderToStaticMarkup(<Told summary={summary} needs_human="Deletes the bucket" />)
    expect(html.indexOf('The page says: “Deletes the bucket”')).toBeGreaterThan(html.indexOf(summary))
    expect(renderToStaticMarkup(<Told summary={summary} />)).not.toContain('The page says')
  })

  it("leaves the console's own card for other calls and for calls that ran", () => {
    expect(render('browser::snapshot')).toBe('')
    expect(render('browser::act', false)).toBe('')
  })
})
