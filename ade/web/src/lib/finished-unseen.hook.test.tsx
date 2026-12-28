// @vitest-environment jsdom
import { Activity, act, useEffect, useState } from 'react'
import { createRoot } from 'react-dom/client'
import { afterEach, expect, it, vi } from 'vitest'
import type { Conversation } from '@/types/chat'
import { FINISHED_UNSEEN_KEY, useFinishedUnseen } from './finished-unseen'

type Row = Pick<Conversation, 'id' | 'status'>

const nothingOpen: ReadonlySet<string> = new Set()
let unseen: ReadonlySet<string>

/** Like the chat panel, it has other state that moves with the list. */
function Panel({ rows }: { rows: Row[] }) {
  const [, setCount] = useState(0)
  useEffect(() => {
    if (rows.length > 0) setCount((count) => count + 1)
  }, [rows])
  unseen = useFinishedUnseen(rows, nothingOpen)
  return null
}

afterEach(() => {
  localStorage.clear()
  vi.unstubAllGlobals()
})

it('marks a chat that finished while the panel had another update waiting', () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  const root = createRoot(document.createElement('div'))
  const show = (status: Row['status']) =>
    act(() => root.render(<Panel rows={[{ id: 'a', status }]} />))
  show('working')
  show('done')
  expect([...unseen]).toEqual(['a'])
  act(() => root.unmount())
})

it('coming back marks nothing that was read elsewhere meanwhile', () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true)
  const root = createRoot(document.createElement('div'))
  const show = (a: Row['status'], shown = true) =>
    act(() =>
      root.render(
        <Activity mode={shown ? 'visible' : 'hidden'}>
          <Panel
            rows={[
              { id: 'a', status: a },
              { id: 'b', status: 'done' },
            ]}
          />
        </Activity>,
      ),
    )
  localStorage.setItem(FINISHED_UNSEEN_KEY, JSON.stringify(['b']))
  show('working')
  expect([...unseen]).toEqual(['b'])
  show('working', false)
  // The other workspace's list: `a` finished in sight there, `b` was opened.
  localStorage.removeItem(FINISHED_UNSEEN_KEY)
  show('done', false)
  show('done')
  expect([...unseen]).toEqual([])
  expect(localStorage.getItem(FINISHED_UNSEEN_KEY)).toBeNull()
  act(() => root.unmount())
})
