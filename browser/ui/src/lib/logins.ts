/**
 * The sign-in picker's calls (`browser::logins::*`): the saved logins for the
 * sign-in field a person has clicked, and filling the one they picked. No
 * password ever reaches this side.
 */

import type { ExtensionIii } from '@iii-dev/console-ui'
import { z } from 'zod'

export const LOGINS_FIND_FUNCTION_ID = 'browser::logins::find'
export const LOGINS_FILL_FUNCTION_ID = 'browser::logins::fill'

/** Longer than a sign-in through all of its forms takes the worker. */
const FILL_TIMEOUT_MS = 90_000

const placeSchema = z.object({ x: z.number(), y: z.number(), width: z.number(), height: z.number() })
const partSchema = z.enum(['username', 'password', 'code'])
const loginSchema = z.object({
  id: z.string(),
  title: z.string(),
  username: z.string().optional(),
  parts: z.array(partSchema),
  sign_in_with: z.object({ provider: z.string(), account: z.string().optional() }).optional(),
})
const foundSchema = z.object({
  provider: z.boolean().default(true),
  place: placeSchema.optional(),
  form: z.string().optional(),
  origin: z.string().optional(),
  logins: z.array(loginSchema),
  unavailable: z.object({ code: z.string(), message: z.string() }).optional(),
})
const filledSchema = z.object({
  submitted: z.boolean(),
  needs_person: z.string().optional(),
  typed: z.array(partSchema),
})

export type SavedLogin = z.infer<typeof loginSchema>
export type FoundLogins = z.infer<typeof foundSchema>
export type FilledLogin = z.infer<typeof filledSchema>

/** Null when nothing is to be shown: no sign-in field has the focus, or no login fits it.
 * Without a password manager set up, `provider` is false and nothing else is there. */
export async function findLogins(iii: ExtensionIii, sessionId: string): Promise<FoundLogins | null> {
  const parsed = foundSchema.safeParse(
    await iii.call<unknown>(LOGINS_FIND_FUNCTION_ID, { session_id: sessionId }, { timeoutMs: 15_000 }),
  )
  if (!parsed.success) return null
  return parsed.data.place || !parsed.data.provider ? parsed.data : null
}

export async function fillLogin(
  iii: ExtensionIii,
  sessionId: string,
  form: string,
  login: string,
): Promise<FilledLogin> {
  return filledSchema.parse(
    await iii.call<unknown>(
      LOGINS_FILL_FUNCTION_ID,
      { session_id: sessionId, form, login },
      { timeoutMs: FILL_TIMEOUT_MS },
    ),
  )
}

/** `shop.example.com` of `https://shop.example.com`. */
export function siteOf(origin: string | undefined): string {
  try {
    return new URL(origin ?? '').host
  } catch {
    return ''
  }
}

/** The second line of a login: its user, or the account it is signed in with. */
export function loginDetail(login: SavedLogin): string {
  const other = login.sign_in_with
  if (!other) return login.username ?? ''
  return `Sign in with ${other.provider}${other.account ? `, ${other.account}` : ''}`
}

/** A login that can only remind: the person presses the site's own button. */
export const isReminder = (login: SavedLogin): boolean => login.parts.length === 0

const WHY: Record<string, string> = {
  page_changed: 'The page changed before anything was typed. Click the field and try again.',
  other_site: 'The sign-in goes on at another site, which this login isn’t saved for. Finish it here yourself.',
  not_secure: 'This form would send the login unprotected, so it was not sent.',
  captcha: 'The login is filled in. Solve the check on the page, then press its sign-in button.',
  code: 'The site wants a code or an approval. Finish it here.',
  missing: 'The site asks for something this login doesn’t have. Finish it here.',
  asked_again: 'The site is asking again. The login may be wrong, or there is one more step to do here.',
  provider: 'The password manager didn’t hand over the login. Try again, or type it yourself.',
  timed_out: 'The site didn’t answer in time. Check the page and carry on here.',
}

/** What to tell the person after a fill, and whether something is left for them. */
export function filledNotice(filled: FilledLogin, login: SavedLogin): { text: string; done: boolean } {
  const who = login.username ? `${login.title}, ${login.username}` : login.title
  if (filled.submitted) return { done: true, text: `Filled in ${who} and sent the form.` }
  return { done: false, text: WHY[filled.needs_person ?? ''] ?? 'The sign-in needs you. Finish it here.' }
}
