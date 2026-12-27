import { describe, expect, it } from 'vitest'
import { type ChatPanel, parseChatPanels } from '@/lib/chat-panels'
import { withChangesApplied } from '@/lib/panel-events'

const ide = { id: 'p1', screen: 'ext:ide' }
const browser = { id: 't2', screen: 'ext:browser' }
const kanban = { id: 't3', screen: 'ext:kanban' }

const panel = (
  screen: string,
  tabs?: { id: string; screen: string }[],
): ChatPanel => ({ id: 'p1', screen, size: 0.4, side: 'right', tabs })

const closed = (screen: string, ...panels: ChatPanel[]) =>
  parseChatPanels(
    withChangesApplied({ chatPanels: { chat: { at: 1, panels } } }, [
      { chatId: 'chat', screen },
    ]),
  ).chat?.panels

describe('a function closes a page of a chat', () => {
  it('keeps the id of a page that is left alone, and the pane its own', () => {
    const left = [expect.objectContaining({ id: 'p1', tabs: [browser] })]
    // Whether the closed page was behind the other or in front of it.
    expect(closed('ext:ide', panel('ext:browser', [ide, browser]))).toEqual(
      left,
    )
    const front = closed('ext:ide', panel('ext:ide', [ide, browser]))
    expect(front).toEqual(left)
    expect(front[0].screen).toBe('ext:browser')
  })

  it("needs no list when the pane's first page is left", () => {
    const [left] = closed('ext:browser', panel('ext:browser', [ide, browser]))
    expect(left).toMatchObject({ id: 'p1', screen: 'ext:ide' })
    expect(left.tabs).toBeUndefined()
  })

  it('brings the last one to the front, as the ADE worker does', () => {
    const [left] = closed('ext:ide', panel('ext:ide', [ide, browser, kanban]))
    expect(left).toMatchObject({
      screen: 'ext:kanban',
      tabs: [browser, kanban],
    })
  })

  it('leaves panels alone that do not hold it, and drops one that is empty', () => {
    const other = { ...panel('ext:browser', [browser]), id: 'p9' }
    expect(closed('ext:ide', panel('ext:ide'), other)).toEqual([other])
  })
})
