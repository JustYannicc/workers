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
  clearNotice: () => void
}

export function useLoginPicker(host: Host, sessionId: string, enabled: boolean): LoginPickerState {
  const [found, setFound] = useState<FoundLogins | null>(null)
  const [filling, setFilling] = useState(false)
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

  const pick = useCallback(
    (login: SavedLogin) => {
      const form = found?.form
      dismiss()
      if (isReminder(login)) {
        setNotice({ done: true, text: `${loginDetail(login)}: use that button on the page.` })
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
  return { found, filling, notice, look, dismiss, pick, clearNotice }
}

interface LoginPickerProps {
  found: FoundLogins
  onPick: (login: SavedLogin) => void
  onDismiss: () => void
}

export function LoginPicker({ found, onPick, onDismiss }: LoginPickerProps) {
  const listRef = useRef<HTMLDivElement>(null)
  const move = (by: number) => {
    const rows = [...(listRef.current?.querySelectorAll('button') ?? [])]
    const at = rows.indexOf(document.activeElement as HTMLButtonElement)
    rows[(at + by + rows.length) % rows.length]?.focus()
  }
  if (found.unavailable) {
    return (
      <div className="br-ui-logins" role="status">
        <StatusPanel variant="warn" headline="No saved logins right now" detail={found.unavailable.message} />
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
