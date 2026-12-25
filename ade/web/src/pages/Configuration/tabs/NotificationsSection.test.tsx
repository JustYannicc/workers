// @vitest-environment jsdom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import {
  resetChatSettingsForTests,
  seedChatSettingsForTests,
} from '@/hooks/use-chat-settings'
import { setChatCapabilitiesForTests } from '@/lib/chat-capabilities'
import { getNoticeSettings, updateNoticeSettings } from '@/lib/notices/settings'
import {
  GENERAL_ANCHOR,
  generalSearchFields,
} from '../lib/general-settings-index'
import { NotificationsSection } from './NotificationsSection'
;(
  globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }
).IS_REACT_ACT_ENVIRONMENT = true

const mocks = vi.hoisted(() => ({ call: vi.fn() }))
vi.mock('@/lib/backend', () => ({ getDefaultBackend: () => ({ id: 'real' }) }))
vi.mock('@/lib/iii-client', () => ({
  getIiiClient: async () => ({
    browserId: 'tab',
    call: mocks.call,
    on: () => () => {},
    observe: () => () => {},
    addConnectionStateListener: () => () => {},
  }),
}))

let root: Root
let host: HTMLElement
let permission: NotificationPermission
const requestPermission = vi.fn(async () => permission)

const settings = (notices?: Record<string, unknown>) => ({
  descriptions: { agent_writes: true },
  ...(notices ? { notices } : {}),
})

async function mount(notices?: Record<string, unknown>) {
  mocks.call.mockResolvedValue(settings(notices))
  seedChatSettingsForTests(settings(notices))
  await act(async () => root.render(<NotificationsSection />))
}
const row = (id: string) => document.getElementById(id)
const trigger = (label: string) =>
  document.querySelector<HTMLElement>(
    `[role="combobox"][aria-label="${label}"]`,
  )
const toggle = (label: string) =>
  document.querySelector<HTMLElement>(`[role="switch"][aria-label="${label}"]`)
const options = () => [
  ...document.querySelectorAll<HTMLElement>('[role="option"]'),
]

async function open(label: string) {
  await act(async () => {
    const element = trigger(label)
    element?.focus()
    element?.dispatchEvent(
      new KeyboardEvent('keydown', { key: 'ArrowDown', bubbles: true }),
    )
  })
}
async function choose(label: string, option: string) {
  await open(label)
  await act(async () => {
    const element = options().find(({ textContent }) => textContent === option)
    element?.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true }))
    element?.dispatchEvent(new MouseEvent('mousemove', { bubbles: true }))
    element?.click()
  })
}

beforeEach(() => {
  localStorage.clear()
  vi.clearAllMocks()
  permission = 'default'
  requestPermission.mockImplementation(async () => permission)
  vi.stubGlobal('isSecureContext', true)
  vi.stubGlobal('Notification', {
    get permission() {
      return permission
    },
    requestPermission,
  })
  setChatCapabilitiesForTests({ notices: true, chatSettings: true })
  host = document.createElement('div')
  document.body.append(host)
  root = createRoot(host)
})
afterEach(async () => {
  await act(async () => root.unmount())
  host.remove()
  setChatCapabilitiesForTests(null)
  resetChatSettingsForTests()
  updateNoticeSettings({ mode: 'sound', onlyNeedsYou: false, showNames: false })
  vi.unstubAllGlobals()
})

describe('Settings › Notifications', () => {
  it('an engine without notices: the bell as before, and no word of notices', async () => {
    setChatCapabilitiesForTests({ notices: false, chatSettings: true })
    await mount({ phone_available: true, phone: 'all' })
    expect(toggle('Completion bell')).not.toBeNull()
    expect(trigger('Chat notifications')).toBeNull()
    expect(trigger('Phone')).toBeNull()
    expect(host.textContent).toContain('Sounds only.')
    const labels = generalSearchFields(true, { notices: false }).map(
      ({ label }) => label,
    )
    expect(labels).toContain('Completion bell')
    expect(labels).not.toContain('Chat notifications')
  })

  it('N28: four choices; who had the bell on has the sound', async () => {
    await mount()
    expect(trigger('Chat notifications')?.textContent).toContain('Sound only')
    await open('Chat notifications')
    expect(options().map(({ textContent }) => textContent)).toEqual([
      'Off',
      'Sound only',
      'Notifications only',
      'Notifications with sound',
    ])
  })

  it('N26: nothing asks the browser until notifications are chosen', async () => {
    await mount()
    await choose('Chat notifications', 'Off')
    expect(getNoticeSettings().mode).toBe('off')
    expect(requestPermission).not.toHaveBeenCalled()
    requestPermission.mockImplementation(async () => {
      permission = 'granted'
      return permission
    })
    await choose('Chat notifications', 'Notifications with sound')
    expect(requestPermission).toHaveBeenCalledOnce()
    expect(getNoticeSettings().mode).toBe('notifications-and-sound')
  })

  it('N27: refused: the old choice stays, and it says what to do', async () => {
    requestPermission.mockImplementation(async () => {
      permission = 'denied'
      return permission
    })
    await mount()
    await choose('Chat notifications', 'Notifications only')
    expect(getNoticeSettings().mode).toBe('sound')
    expect(row(GENERAL_ANCHOR.chatNotices)?.textContent).toContain(
      'Allow notifications in your browser or system settings',
    )
  })

  it('N27: taken away later: it says so, and the choice is still there', async () => {
    permission = 'granted'
    updateNoticeSettings({ mode: 'notifications-and-sound' })
    await mount()
    expect(host.querySelector('[role="alert"]')).toBeNull()
    await act(async () => {
      permission = 'denied'
      window.dispatchEvent(new Event('focus'))
    })
    expect(host.querySelector('[role="alert"]')?.textContent).toContain(
      'no longer allows notifications',
    )
    expect(trigger('Chat notifications')?.textContent).toContain(
      'Notifications with sound',
    )
  })

  it('N27: a browser without notifications says so and keeps the sound', async () => {
    vi.stubGlobal('Notification', undefined)
    await mount()
    await choose('Chat notifications', 'Notifications only')
    expect(getNoticeSettings().mode).toBe('sound')
    expect(host.textContent).toContain('need a supported browser over HTTPS')
  })

  it('N22, N28: the two switches, idle while everything is off', async () => {
    await mount()
    await act(async () => toggle('Show chat names in notices')?.click())
    await act(async () => toggle('Only when a chat needs me')?.click())
    expect(getNoticeSettings()).toMatchObject({
      showNames: true,
      onlyNeedsYou: true,
    })
    await act(async () => updateNoticeSettings({ mode: 'off' }))
    expect(
      toggle('Only when a chat needs me')?.hasAttribute('data-disabled'),
    ).toBe(true)
  })

  it('N30, N31: no way to a phone: none is promised, and it says what that means', async () => {
    await mount({ phone: 'all' })
    expect(trigger('Phone')).toBeNull()
    expect(host.textContent).toContain(
      'With the ADE closed on every device, nothing arrives.',
    )
  })

  it('N29: the phone, once for all devices, and its quiet hours', async () => {
    await mount({ phone_available: true, phone: 'off', quiet_hours: null })
    expect(toggle('Quiet hours')).toBeNull()
    await open('Phone')
    expect(options().map(({ textContent }) => textContent)).toEqual([
      'Off',
      'When a chat needs me',
      'Everything',
    ])
    mocks.call.mockResolvedValue(
      settings({ phone_available: true, phone: 'all', quiet_hours: null }),
    )
    await choose('Phone', 'Everything')
    expect(mocks.call).toHaveBeenCalledWith('harness::chat-settings::set', {
      patch: { notices: { phone: 'all' } },
    })
    expect(host.textContent).not.toContain('nothing arrives')
    await act(async () => toggle('Quiet hours')?.click())
    expect(mocks.call).toHaveBeenLastCalledWith('harness::chat-settings::set', {
      patch: {
        notices: {
          quiet_hours: {
            from: '22:00',
            to: '07:00',
            time_zone: expect.any(String),
          },
        },
      },
    })
  })

  it('N29: a choice the harness refuses is put back, and it says so', async () => {
    await mount({ phone_available: true, phone: 'off' })
    mocks.call.mockImplementation(async (id: string) => {
      if (id === 'harness::chat-settings::set') throw new Error('disk full')
      return settings({ phone_available: true, phone: 'off' })
    })
    await choose('Phone', 'Everything')
    expect(host.textContent).toContain('Not saved: disk full')
    expect(trigger('Phone')?.textContent).toContain('Off')
  })
})
