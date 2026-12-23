import type { ExtensionIii } from '@iii-dev/console-ui'
import { describe, expect, it } from 'vitest'
import { filledNotice, fillLogin, findLogins, isReminder, loginDetail, reminder, type SavedLogin, siteOf } from './logins'

const sam: SavedLogin = { id: 'sam', title: 'Shop', username: 'sam@example.com', parts: ['username', 'password'], fills: true }
const google: SavedLogin = {
  id: 'g',
  title: 'Shop with Google',
  parts: [],
  sign_in_with: { provider: 'Google', account: 'sam@example.com' },
  fills: false,
}

function answering(answer: unknown) {
  const calls: [string, unknown][] = []
  const iii = {
    call: async (id: string, payload: unknown) => {
      calls.push([id, payload])
      return answer
    },
  } as unknown as ExtensionIii
  return { calls, iii }
}

describe('saved logins', () => {
  it('shows nothing without a field to put the list under, or for an answer it does not know', async () => {
    expect(await findLogins(answering({ logins: [sam] }).iii, 's1')).toBeNull()
    expect(await findLogins(answering({ logins: 'no' }).iii, 's1')).toBeNull()
    const place = { x: 1, y: 2, width: 3, height: 4 }
    const found = await findLogins(answering({ place, form: 'f', logins: [sam, google] }).iii, 's1')
    expect(found?.logins).toEqual([sam, google])
    expect((await findLogins(answering({ provider: false, logins: [] }).iii, 's1'))?.provider).toBe(false)
  })

  it('fills by the names of the form and the login, and passes nothing else on', async () => {
    const { calls, iii } = answering({ submitted: true, typed: ['username', 'password'], password: 'p' })
    expect(await fillLogin(iii, 's1', 'f', 'sam')).toEqual({ submitted: true, typed: ['username', 'password'] })
    expect(calls).toEqual([['browser::logins::fill', { session_id: 's1', form: 'f', login: 'sam' }]])
  })

  it('asks a locked password manager only when the person wants it to', async () => {
    const place = { x: 1, y: 2, width: 3, height: 4 }
    const locked = { title: 'Show my logins', message: 'Touch ID on your Mac' }
    const { calls, iii } = answering({ place, locked, logins: [] })
    expect((await findLogins(iii, 's1'))?.locked).toEqual(locked)
    await findLogins(iii, 's1', true)
    expect(calls.map(([, payload]) => payload)).toEqual([
      { session_id: 's1', unlock: false },
      { session_id: 's1', unlock: true },
    ])
  })

  it('presses the page’s button for a login without a password, and says so', () => {
    const pressed: SavedLogin = { id: 'a', title: 'Shop', parts: [], fills: false, press: 'Apple' }
    expect([loginDetail(pressed), isReminder(pressed)]).toEqual(['Sign in with Apple', false])
    const notice = filledNotice({ submitted: false, needs_person: 'other_account', typed: [] }, pressed)
    expect(notice).toEqual({ done: true, text: 'Pressed “Sign in with Apple”. Carry on with that account.' })
    expect(reminder({ ...pressed, press: undefined })).toContain('no password saved')
    expect(reminder({ ...pressed, parts: ['password'], press: undefined })).toContain('everything this form asks for')
    expect(reminder(google)).toBe('Sign in with Google, sam@example.com: use that button on the page.')
  })

  it('says what a login is, and which one only reminds', () => {
    expect([loginDetail(sam), isReminder(sam)]).toEqual(['sam@example.com', false])
    expect([loginDetail(google), isReminder(google)]).toEqual(['Sign in with Google, sam@example.com', true])
    expect(siteOf('https://shop.example.com:8443')).toBe('shop.example.com:8443')
    expect(siteOf(undefined)).toBe('')
  })

  it('never claims a sign-in that was handed to the person, whatever the reason is called', () => {
    expect(filledNotice({ submitted: true, typed: [] }, sam).done).toBe(true)
    for (const needs_person of ['captcha', 'code', 'asked_again', 'several_forms', 'asks_more', 'password_field', 'typed_changed', 'new']) {
      const notice = filledNotice({ submitted: false, needs_person, typed: [] }, sam)
      expect(notice.done).toBe(false)
      expect(notice.text.length).toBeGreaterThan(10)
    }
  })
})
