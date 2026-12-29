// The cloud's frame around the worker's places: Home's tabs and their counts, an environment's tabs, Find, the bell,
// the account menu (what the old top bar, sidebar and Home's Account panel offered, in one place).
import { act } from 'react'
import { describe, expect, it, vi } from 'vitest'
import { alerts } from '../fixtures/alerts'
import { routeFromContext } from '../route'
import { board, btn, byText, click, ctx, el, flush, mount, place, tab, text, usePage, where } from './util'

usePage()
const settle = async () => {
  for (let i = 0; i < 5; i++) await flush()
}
const tabNames = () => [...el.querySelectorAll('.cl-tabs [role=tab]')].map((t) => t.firstChild?.textContent)

describe('Home', () => {
  it('has the cloud header and the four tabs; Projects is the page it opens on', async () => {
    await board('home')
    await settle()
    expect(tabNames()).toEqual(['Projects', 'Needs you', 'Deployments', 'Account'])
    expect(place()).toBe('Projects')
    expect(el.querySelector('.cl-head .cl-mark')?.textContent).toBe('Cloud')
    // Home is the team's scope: the team switcher is the one switcher.
    expect(el.querySelectorAll('nav[aria-label=Location] button[aria-haspopup]')).toHaveLength(1)
    expect(el.querySelector('button[aria-label^="Team:"]')).not.toBeNull()
  })

  it('Needs you wears the count of what needs the person; its tab shows that list alone', async () => {
    await board('home')
    await settle()
    const n = tab('Needs you')?.querySelector('.cl-count')
    expect(Number(n?.textContent)).toBeGreaterThan(0)
    expect(n?.getAttribute('data-tone')).toBe('warn')
    await click(tab('Needs you'))
    expect(place()).toBe('Needs you')
    expect(el.querySelector('section[aria-label="Needs you"]')).not.toBeNull()
    expect(el.querySelector('[role=table][aria-label="Projects on this machine"]')).toBeNull()
  })

  it('Deployments and Account are tabs: the newest deployments, and who is signed in with Sign out and Switch account', async () => {
    await board('home')
    await settle()
    await click(tab('Deployments'))
    expect(el.querySelector('section[aria-label="Recent deployments"]')).not.toBeNull()
    await click(tab('Account'))
    expect(place()).toBe('Account')
    expect(text()).toContain('Signed in as')
    expect(btn('Sign out')).not.toBeNull()
    expect(btn('Switch account')).not.toBeNull()
    await click(tab('Projects'))
    expect(el.querySelector('[role=table][aria-label="Projects on this machine"]')).not.toBeNull()
  })

  it('a deep link names its tab', () => {
    expect(routeFromContext({ at: 'start', tab: 'needs' })).toEqual({ at: 'start', tab: 'needs' })
    expect(routeFromContext({ at: 'start', tab: 'projects' })).toEqual({ at: 'start' })
    expect(routeFromContext({ at: 'start', tab: 'nowhere' })).toEqual({ at: 'start' })
  })
})

describe('an environment', () => {
  it('Activity and Settings are routes with a body each; a context reaches them', async () => {
    expect(routeFromContext({ at: 'activity', env: 'e1' })).toEqual({ at: 'activity', env: 'e1' })
    expect(routeFromContext({ at: 'settings', env: 'e1' })).toEqual({ at: 'settings', env: 'e1' })
    await board('manage-home')
    await settle()
    await click(tab('Settings'))
    expect(where()).toBe('Home / registry · dev / Settings')
    await click(tab('Activity'))
    expect(where()).toBe('Home / registry · dev / Activity')
    await click(tab('Overview'))
    expect(where()).toBe('Home / registry · dev')
  })

  it('Open in iii cloud is the header link to this environment, and the mark goes Home', async () => {
    await board('manage-home')
    await settle()
    const link = byText('a', 'Open in iii cloud')
    expect(link?.getAttribute('href')).toBe('https://cloud.iii.dev/iii/registry/dev')
    expect(link?.closest('.cl-head')).not.toBeNull()
    await click(el.querySelector('.cl-mark'))
    expect(where()).toBe('Projects')
  })

  it('Find lists the environments and deployments of the project and opens the one chosen', async () => {
    await board('manage-home')
    await settle()
    const input = el.querySelector('.cl-find input') as HTMLInputElement
    const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')?.set
    const { act } = await import('react')
    input.focus()
    await act(async () => {
      set?.call(input, 'production')
      input.dispatchEvent(new Event('input', { bubbles: true }))
    })
    const hit = [...el.querySelectorAll('.cl-find-list button')].find((b) => b.textContent?.startsWith('production'))
    expect(hit?.textContent).toContain('Environment')
  })
})

describe('the bell and the account', () => {
  it('the mounted bell catches up after a missed push and keeps the latest list on failure', async () => {
    const status = (await import('../fixtures/index')).boards['manage-home'].status
    let answer: unknown = { alerts }
    const h = await mount(status, ctx({ at: 'env', env: '' }), {
      'iii-cloud::alerts': () => {
        if (answer instanceof Error) throw answer
        return answer
      },
    })
    await settle()
    const bell = el.querySelector('.cl-head button[aria-label^="Alerts"]')
    expect(bell?.textContent).toBe(String(alerts.length))
    const reconnect = async () => {
      h.connection('disconnected')
      await act(async () => h.connection('connected'))
    }
    answer = { alerts: [] }
    await reconnect()
    expect(el.contains(bell)).toBe(true)
    expect(bell?.getAttribute('aria-label')).toBe('Alerts: none')

    let finish: () => void = () => undefined
    answer = new Promise((resolve) => {
      finish = () => resolve({ alerts: [] })
    })
    await reconnect()
    const handler = [...h.handlers.keys()].find((id) => id.includes('::alerts::bell::'))!
    act(() => {
      void h.handlers.get(handler)?.({ kind: 'alerts', id: 'current', record: { alerts } })
    })
    expect(bell?.textContent).toBe(String(alerts.length))
    await act(async () => finish())
    expect(bell?.textContent).toBe(String(alerts.length))

    // One that comes late says nothing about now.
    const push = (rev: number, list: unknown[]) =>
      act(() => {
        void h.handlers.get(handler)?.({ kind: 'alerts', id: 'current', rev, record: { alerts: list } })
      })
    push(10, [])
    push(9, alerts)
    expect(bell?.getAttribute('aria-label')).toBe('Alerts: none')
    push(11, alerts)

    vi.useFakeTimers()
    answer = new Error('Offline')
    await reconnect()
    expect(bell?.textContent).toBe(String(alerts.length))
    expect(h.calls.filter((c) => c.id === 'iii-cloud::alerts')).toHaveLength(4)
    // Asked again until somebody answers.
    answer = { alerts: [] }
    await act(async () => void (await vi.advanceTimersByTimeAsync(5_000)))
    expect(bell?.getAttribute('aria-label')).toBe('Alerts: none')
    vi.useRealTimers()
  })

  it('the bell counts the alerts of the worker and lists them; the account menu has Sign out and Switch account', async () => {
    await mount((await import('../fixtures/index')).boards['manage-home'].status, ctx({ at: 'env', env: '' }), {
      'iii-cloud::alerts': { alerts },
    })
    await settle()
    const bell = el.querySelector('.cl-head button[aria-label^="Alerts"]')
    expect(bell?.getAttribute('aria-label')).toBe(`Alerts: ${alerts.length} from iii cloud`)
    expect(bell?.textContent).toBe(String(alerts.length))
    await click(bell)
    expect(el.querySelectorAll('[role=menu][aria-label=Alerts] [role=menuitem]')).toHaveLength(alerts.length)
    await click(el.querySelector('.cl-head button[aria-label^="Account:"]'))
    const items = [...el.querySelectorAll('[role=menu][aria-label="Account menu"] [role=menuitem]')].map(
      (i) => i.textContent,
    )
    expect(items).toEqual(['Switch account', 'Sign out'])
  })
})
