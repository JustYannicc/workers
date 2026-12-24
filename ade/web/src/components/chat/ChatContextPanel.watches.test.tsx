// @vitest-environment jsdom

import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { TooltipProvider } from '@/components/shadcn/tooltip'
import type { SessionObserverInfo } from '@/lib/backend/observers'
import { resetFoldedGroups } from '@/lib/context-groups'
import type { SystemMessage } from '@/types/chat'
;(
  globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }
).IS_REACT_ACT_ENVIRONMENT = true

const mocks = vi.hoisted(() => ({ call: vi.fn(), observe: vi.fn() }))
vi.mock('@/lib/iii-client', () => ({
  getIiiClient: () =>
    Promise.resolve({ call: mocks.call, observe: mocks.observe }),
}))

import { ChatContextPanel } from './ChatContextPanel'

/** The made-up worker `parcels` keeps the standard; each verb can fail. */
let answers: Record<string, unknown>
const ACTIVE = {
  watch_id: 'w1',
  parcel: 'P-77',
  status: 'active',
  snapshot: { state: 'out_for_delivery' },
}
const ENDED = {
  ...ACTIVE,
  status: 'completed',
  stopped_because: 'done',
  snapshot: { state: 'delivered' },
}

const observer = (
  id: string,
  extra: Partial<SessionObserverInfo> = {},
): SessionObserverInfo => ({
  id,
  functionId: 'parcels::parcel::on-event',
  args: { watch_id: 'w1' },
  delivery: { kind: 'notify' },
  action: 'The parcel needs you',
  ...extra,
})

/** What the chat holds once an observer delivered and is gone. */
const delivered = (observer_id: string): SystemMessage =>
  ({
    id: `e_obsfired_${observer_id}_1`,
    role: 'system',
    kind: 'observer-fired',
    content: 'fired',
    createdAt: 1,
    observer: {
      observer_id,
      target: 'harness::send',
      function_id: 'parcels::parcel::on-event',
      args: { watch_id: 'w1' },
      action: 'The parcel needs you',
      once: true,
      retired: true,
      retirement_reason: 'once_consumed',
      fired_at: 1,
    },
  }) as SystemMessage

let root: Root
let container: HTMLElement

async function render({
  observers = [observer('o1')],
  observerEvents = [],
  active = true,
}: {
  observers?: SessionObserverInfo[]
  observerEvents?: SystemMessage[]
  active?: boolean
} = {}) {
  await act(async () => {
    root.render(
      <TooltipProvider delay={0}>
        <ChatContextPanel
          conversation={{
            id: 's1',
            title: 's1',
            model: null,
            messages: [],
            createdAt: 1,
            updatedAt: 1,
          }}
          conversations={[]}
          connectionState="connected"
          observers={observers}
          observerEvents={observerEvents}
          observersListed
          onDisposeObserver={vi.fn()}
          onOpenConversation={vi.fn()}
          shellAvailable={false}
          githubAvailable={false}
          active={active}
        />
      </TooltipProvider>,
    )
  })
  await settle()
}

const settle = () =>
  act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 0))
  })

const click = async (element: Element | null | undefined) => {
  expect(element).toBeTruthy()
  await act(async () => (element as HTMLElement).click())
  await settle()
}

const watchRows = () =>
  [...container.querySelectorAll('[data-watch-row]')] as HTMLElement[]
const observerRows = () => container.querySelectorAll('[data-observer-row]')
const callsOf = (id: string) => mocks.call.mock.calls.filter(([f]) => f === id)
const dialog = () => document.querySelector('[role="alertdialog"]')
const confirm = () =>
  click(
    dialog()?.querySelector('[data-slot="dialog-footer"] button:last-child'),
  )

beforeEach(() => {
  window.localStorage.clear()
  resetFoldedGroups()
  answers = {
    'parcels::parcel::watch-status': ACTIVE,
    'parcels::parcel::unwatch': {
      ...ACTIVE,
      status: 'stopped',
      stopped_because: 'unwatched',
    },
    'harness::observers::dispose': { removed: true },
  }
  mocks.observe.mockReset()
  mocks.call.mockReset()
  mocks.call.mockImplementation((id: string) => {
    const answer = answers[id]
    return answer === undefined || answer instanceof Error
      ? Promise.reject(answer ?? new Error(`no function ${id}`))
      : Promise.resolve(answer)
  })
  container = document.createElement('div')
  document.body.appendChild(container)
  root = createRoot(container)
})

afterEach(async () => {
  await act(async () => root.unmount())
  document.body.innerHTML = ''
})

describe('a watch in the Observers section', () => {
  it('says what is being watched, for a worker the console never heard of', async () => {
    await render({ observers: [observer('o1', { namespace: 'home' })] })
    expect(watchRows().map((row) => row.textContent)).toEqual([
      'Watching P-77out for delivery',
    ])
    expect(observerRows()).toHaveLength(0)
    expect(callsOf('parcels::parcel::watch-status')).toEqual([
      [
        'parcels::parcel::watch-status',
        { watch_id: 'w1' },
        { namespace: 'home' },
      ],
    ])
  })

  it('leaves the observer’s row when watch-status is missing', async () => {
    delete answers['parcels::parcel::watch-status']
    await render()
    expect(watchRows()).toHaveLength(0)
    expect(observerRows()).toHaveLength(1)
    expect(container.textContent).toContain('The parcel needs you')
  })

  it('is still watching while its observer has delivered and none is back yet', async () => {
    await render({ observers: [], observerEvents: [delivered('o1')] })
    expect(watchRows()).toHaveLength(1)
    expect(watchRows()[0].dataset.watchRow).toBe('live')
  })

  it('is one row, however often the chat observed it again', async () => {
    await render({
      observers: [observer('o3')],
      observerEvents: [delivered('o1'), delivered('o2')],
    })
    expect(watchRows()).toHaveLength(1)
    expect(observerRows()).toHaveLength(0)
  })

  it('reads when it comes into sight and when the event arrives, and observes nothing itself', async () => {
    await render({ active: false })
    expect(callsOf('parcels::parcel::watch-status')).toHaveLength(0)
    await render()
    await render()
    expect(callsOf('parcels::parcel::watch-status')).toHaveLength(1)

    answers['parcels::parcel::watch-status'] = ENDED
    await render({ observers: [], observerEvents: [delivered('o1')] })
    expect(callsOf('parcels::parcel::watch-status')).toHaveLength(2)
    expect(watchRows()[0].textContent).toBe('Watched P-77Ended: delivered')
    expect(watchRows()[0].querySelector('[role="switch"]')).toBeNull()
    expect(mocks.observe).not.toHaveBeenCalled()
  })
})

describe('turning a watch off', () => {
  const open = async () => {
    await render()
    await click(watchRows()[0].querySelector('[role="switch"]'))
    expect(dialog()?.textContent).toContain('Stop watching P-77?')
  }

  it('ends the watch first, then removes the observer', async () => {
    await open()
    await confirm()
    const order = mocks.call.mock.calls
      .map(([id, payload]) => [id, payload])
      .filter(([id]) => /unwatch|dispose/.test(id as string))
    expect(order).toEqual([
      ['parcels::parcel::unwatch', { watch_id: 'w1' }],
      ['harness::observers::dispose', { observer_id: 'o1', session_id: 's1' }],
    ])
    expect(watchRows()[0].textContent).toBe(
      'Watched P-77Ended: it was turned off',
    )
  })

  it('keeps the observer when the watch cannot be stopped', async () => {
    answers['parcels::parcel::unwatch'] = new Error('store is locked')
    await open()
    await confirm()
    expect(dialog()?.textContent).toContain(
      'Still watching, and this chat is still told: store is locked',
    )
    expect(callsOf('harness::observers::dispose')).toHaveLength(0)
    expect(watchRows()[0].dataset.watchRow).toBe('live')
  })

  it('says the watch is off when only the observer stayed, and retries that alone', async () => {
    answers['harness::observers::dispose'] = new Error('no answer')
    await open()
    await confirm()
    expect(dialog()?.textContent).toContain(
      'The watch is off, but its observer is still listed: no answer',
    )
    answers['harness::observers::dispose'] = { removed: true }
    await confirm()
    expect(callsOf('parcels::parcel::unwatch')).toHaveLength(1)
    expect(callsOf('harness::observers::dispose')).toHaveLength(2)
  })
})
