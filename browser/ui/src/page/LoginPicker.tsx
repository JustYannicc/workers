/**
 * The sign-in picker: a list of saved logins under the sign-in field the
 * person clicked. It is drawn by the console over the picture of the page, so
 * the page neither sees it nor can press it.
 */

import { type Host, StatusPanel } from '@iii-dev/console-ui'
import { useCallback, useEffect, useRef, useState } from 'react'
import { errorMessage } from '../lib/browser'
import {
  type FoundLogins,
  filledNotice,
  fillLogin,
  findLogins,
  isReminder,
  loginDetail,
  reminder,
  type SavedLogin,
  siteOf,
} from '../lib/logins'

/** Lets the click reach the page and its field take the focus. */
const LOOK_AFTER_MS = 150

export interface LoginNotice {
  text: string
  done: boolean
}

export interface LoginPickerState {
  found: FoundLogins | null
  /** A login is being typed: the page takes no input meanwhile. */
  filling: boolean
  notice: LoginNotice | null
  /** The person did something in the page after which a field may have the focus. */
  look: () => void
  dismiss: () => void
  pick: (login: SavedLogin) => void
  /** Asks the person's locked password manager for the logins; it asks them in turn. */
  unlock: () => void
  /** The password manager is waiting for them. */
  unlocking: boolean
  clearNotice: () => void
}

export function useLoginPicker(host: Host, sessionId: string, enabled: boolean): LoginPickerState {
  const [found, setFound] = useState<FoundLogins | null>(null)
  const [filling, setFilling] = useState(false)
  const [unlocking, setUnlocking] = useState(false)
  const [notice, setNotice] = useState<LoginNotice | null>(null)
  // Only the newest look may show anything, and a dismiss ends the one under way.
  const turnRef = useRef(0)
  const timerRef = useRef<number | undefined>(undefined)

  // No password manager is set up: this tab does not ask at every click.
  const offRef = useRef(false)

  const dismiss = useCallback(() => {
    turnRef.current += 1
    window.clearTimeout(timerRef.current)
    setFound(null)
    setUnlocking(false)
  }, [])
  useEffect(() => dismiss, [dismiss])

  const look = useCallback(() => {
    dismiss()
    if (!enabled || offRef.current) return
    const turn = turnRef.current
    timerRef.current = window.setTimeout(() => {
      findLogins(host.iii, sessionId).then(
        (next) => {
          if (next?.provider === false) offRef.current = true
          else if (turn === turnRef.current) setFound(next)
        },
        // No picker is not a failure of the page: the person types as before.
        () => {},
      )
    }, LOOK_AFTER_MS)
  }, [host, sessionId, enabled, dismiss])

  const unlock = useCallback(() => {
    turnRef.current += 1
    const turn = turnRef.current
    const mine = (then: () => void) => {
      if (turn !== turnRef.current) return
      setUnlocking(false)
      then()
    }
    setUnlocking(true)
    findLogins(host.iii, sessionId, true).then(
      (next) =>
        mine(() => {
          setFound(next)
          if (!next) setNotice({ done: false, text: 'The page changed meanwhile. Click the field and try again.' })
        }),
      (err: unknown) =>
        mine(() => {
          setFound(null)
          setNotice({ done: false, text: errorMessage(err) })
        }),
    )
  }, [host, sessionId])

  const pick = useCallback(
    (login: SavedLogin) => {
      const form = found?.form
      dismiss()
      if (isReminder(login)) {
        setNotice({ done: true, text: reminder(login) })
        return
      }
      if (!form) return
      setNotice(null)
      setFilling(true)
      fillLogin(host.iii, sessionId, form, login.id)
        .then(
          (filled) => setNotice(filledNotice(filled, login)),
          (err: unknown) => setNotice({ done: false, text: errorMessage(err) }),
        )
        .finally(() => setFilling(false))
    },
    [host, sessionId, found, dismiss],
  )

  const clearNotice = useCallback(() => setNotice(null), [])
  return { found, filling, notice, look, dismiss, pick, unlock, unlocking, clearNotice }
}

interface LoginPickerProps {
  found: FoundLogins
  onPick: (login: SavedLogin) => void
  onDismiss: () => void
  onUnlock: () => void
  unlocking: boolean
}

export function LoginPicker({ found, onPick, onDismiss, onUnlock, unlocking }: LoginPickerProps) {
  const listRef = useRef<HTMLDivElement>(null)
  const move = (by: number) => {
    const rows = [...(listRef.current?.querySelectorAll('button') ?? [])]
    const at = rows.indexOf(document.activeElement as HTMLButtonElement)
    rows[(at + by + rows.length) % rows.length]?.focus()
  }
  if (found.unavailable) {
    return (
      <div className="br-ui-logins" role="status">
        <StatusPanel variant="warn" headline="Nothing filled in" detail={found.unavailable.message} />
      </div>
    )
  }
  if (found.locked) {
    return (
      <div className="br-ui-logins" role="group" aria-label="saved logins">
        <p className="br-ui-logins-head">Sign in to {siteOf(found.origin)}</p>
        <button type="button" className="br-ui-login" disabled={unlocking} onClick={onUnlock}>
          <span className="br-ui-login-title">{unlocking ? 'Waiting for you…' : found.locked.title}</span>
          <span className="br-ui-login-detail">{found.locked.message}</span>
        </button>
        <button type="button" className="br-ui-login is-own" onClick={onDismiss}>
          Type it myself
        </button>
      </div>
    )
  }
  return (
    <div
      ref={listRef}
      className="br-ui-logins"
      role="group"
      aria-label="saved logins"
      onKeyDown={(event) => {
        if (event.key === 'ArrowDown') move(1)
        else if (event.key === 'ArrowUp') move(-1)
        else if (event.key === 'Escape') onDismiss()
        else return
        event.preventDefault()
      }}
    >
      <p className="br-ui-logins-head">Saved logins for {siteOf(found.origin)}</p>
      {found.logins.map((login) => (
        <button key={login.id} type="button" className="br-ui-login" onClick={() => onPick(login)}>
          <span className="br-ui-login-title">{login.title}</span>
          <span className="br-ui-login-detail">{loginDetail(login)}</span>
        </button>
      ))}
      <button type="button" className="br-ui-login is-own" onClick={onDismiss}>
        Type it myself
      </button>
    </div>
  )
}
