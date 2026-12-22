/**
 * Runs in the page's top document, in an isolated world of its own, for the
 * sign-in picker (`src/logins.rs`): which fields are a sign-in form, typing a
 * login into them, and what the page shows after.
 *
 * What a field or a form is comes from DuckDuckGo's classifier (vendor/).
 * Nothing here decides which site this is: the worker compares the origin
 * Chromium reports, and passes the one it approved to `fill`, which checks it
 * again in the same turn as it types.
 *
 * Built by build.mjs into dist/login-form.js, one expression that is an
 * object of the functions below.
 */
import FormAnalyzer from './vendor/duckduckgo-autofill/src/Form/FormAnalyzer.js'
import { createMatching } from './vendor/duckduckgo-autofill/src/Form/matching.js'
import { isLikelyASubmitButton, isPotentiallyViewable } from './vendor/duckduckgo-autofill/src/autofill-utils.js'

/** What this world did to the document. It lives as long as the document does. */
const state = (globalThis.__iiiTyped ??= { armed: false, fields: new Set(), sent: false, stopped: false, values: [] })

const setNative = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set

const setArea = Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set
/** Empties a field, and the copy some pages (React's) keep of it in the HTML. */
const empty = (field) => {
  ;(field instanceof HTMLTextAreaElement ? setArea : setNative).call(field, '')
  if (field.hasAttribute('value')) field.setAttribute('value', '')
}

/** Sets a field as typing would, with each event once: a code form may send itself on `input`. */
const type = (field, value) => {
  field.focus()
  field.dispatchEvent(new KeyboardEvent('keydown', { bubbles: true, composed: true }))
  if (value === '') empty(field)
  else setNative.call(field, value)
  field.dispatchEvent(new InputEvent('input', { bubbles: true, composed: true, inputType: 'insertText' }))
  field.dispatchEvent(new KeyboardEvent('keyup', { bubbles: true, composed: true }))
  field.dispatchEvent(new Event('change', { bubbles: true }))
}

const inAddress = (url) => {
  const query = URL.parse(url)?.searchParams
  return query ? [...query.values()].some((given) => state.values.some((value) => given.includes(value))) : false
}

const arm = () => {
  if (state.armed) return
  state.armed = true
  window.addEventListener('submit', () => {
    state.sent = true
  }, true)
  // A form without `method="post"` that no page script takes over would send the password in the
  // address, and so into the history and every log on the way.
  globalThis.navigation?.addEventListener('navigate', (event) => {
    if (event.cancelable && inAddress(event.destination.url)) {
      event.preventDefault()
      state.stopped = true
    }
  })
  // The page may be kept for "back", fields and all. What it sends has been taken by now.
  window.addEventListener('pagehide', () => {
    for (const field of [...state.fields, ...holding(state.values)]) empty(field)
  })
}

const TEXT = new Set(['text', 'email', 'tel', ''])
const BUTTONS = 'button, input[type=submit], input[type=button], input[type=image], [role=button]'
/** A button that signs in with another account, never this form's own. */
const OTHER_WAY =
  /google|apple|facebook|microsoft|github|gitlab|linkedin|twitter|slack|discord|amazon|okta|passkey|security key|\bsso\b|single sign|qr|forgot|create|sign ?up|register/i

/** Whether a person can see the element and reach it: in view of layout, not merely in the tree. */
const shown = (el) => {
  const box = el.getBoundingClientRect()
  if (box.width < 2 || box.height < 2) return false
  return el.checkVisibility({ opacityProperty: true, visibilityProperty: true })
}

/** Every element matching `selector`, open shadow trees included, in document order. */
const all = (selector, root = document) => {
  const found = []
  const walk = (node) => {
    for (const el of node.querySelectorAll('*')) {
      if (el.matches(selector)) found.push(el)
      if (el.shadowRoot) walk(el.shadowRoot)
    }
  }
  walk(root)
  return found
}

const focused = () => {
  let el = document.activeElement
  while (el?.shadowRoot?.activeElement) el = el.shadowRoot.activeElement
  return el
}

/** The form, or for loose inputs the nearest ancestor that also holds a button. */
const groupOf = (input) => {
  if (input.form) return input.form
  let el = input
  while (el.parentElement && el.parentElement !== document.body) {
    el = el.parentElement
    if (el.querySelector(BUTTONS)) return el
  }
  return el
}

const autocomplete = (el, token) =>
  (el.getAttribute('autocomplete') ?? '').toLowerCase().split(/\s+/).includes(token)

/** The sign-in fields of one group: at most one of each. */
const classify = (group, inputs, matching) => {
  const analysis = new FormAnalyzer(group, null, inputs[0], matching)
  const { isHybrid, isLogin, isSignup } = analysis
  // A code asked for one digit to a box.
  const boxes = inputs.filter((input) => input.maxLength === 1)
  if (boxes.length >= 4 && boxes.length <= 8) {
    return { boxes, code: boxes[0], group, password: undefined, username: undefined }
  }
  const users = []
  const current = []
  const fresh = []
  const codes = []
  for (const input of inputs) {
    const [main, sub, variant] = matching.inferInputType(input, group, { isHybrid, isLogin, isSignup }).split('.')
    if (autocomplete(input, 'one-time-code') || sub === 'totp') codes.push(input)
    else if (input.type === 'password' || sub === 'password') {
      const isNew = autocomplete(input, 'new-password') || variant === 'new' || (!variant && isSignup)
      ;(isNew && !autocomplete(input, 'current-password') ? fresh : current).push(input)
    } else if (sub === 'username' || (main === 'identities' && sub === 'emailAddress')) users.push(input)
  }
  // One password field is a sign-in unless the form is a sign-up or the field says "new".
  if (current.length === 0 && fresh.length === 1 && !isSignup && !autocomplete(fresh[0], 'new-password')) {
    current.push(...fresh.splice(0))
  }
  if (fresh.length > 0) return null
  const [password] = current
  // The text field a person fills right before the password is the user, whatever it is called.
  const before = password
    ? inputs.slice(0, inputs.indexOf(password)).filter((input) => TEXT.has(input.type) && !codes.includes(input))
    : []
  const username = users.find((user) => before.includes(user)) ?? before.at(-1) ?? (password ? undefined : users[0])
  // A lone user or email field is a sign-in's first step only when its form says so: a newsletter
  // asks for an email too.
  if (!password && codes.length === 0 && !(username && (isLogin || isHybrid || autocomplete(username, 'username')))) {
    return null
  }
  return { code: codes[0], group, password, username: codes.length > 0 && !password ? undefined : username }
}

/** The page's sign-in forms, the one with the focus first, then one with a password. */
const forms = () => {
  const matching = createMatching()
  const groups = new Map()
  for (const input of all('input')) {
    const usable = !input.disabled && !input.readOnly && (TEXT.has(input.type) || input.type === 'password' || input.type === 'number')
    if (!usable || !shown(input) || !isPotentiallyViewable(input)) continue
    const group = groupOf(input)
    groups.set(group, [...(groups.get(group) ?? []), input])
  }
  const active = focused()
  const found = [...groups].map(([group, inputs]) => classify(group, inputs, matching)).filter((form) => form !== null)
  const rank = (form) => (fieldsOf(form).some(([, el]) => el === active) || form.boxes?.includes(active) ? 0 : form.password ? 1 : 2)
  return { active, found: found.sort((a, b) => rank(a) - rank(b)), matching }
}

const fieldsOf = (form) => ['username', 'password', 'code'].flatMap((name) => (form[name] ? [[name, form[name]]] : []))

/** The answer a solved captcha leaves in the page. */
const SOLVED = '[name=g-recaptcha-response], [name=h-captcha-response], [name=cf-turnstile-response]'

/** A captcha a person has yet to solve: a visible one, not the badge a page carries along. */
const captcha = () =>
  !all(SOLVED).some((field) => field.value !== '') &&
  all('iframe').some((frame) => {
    const box = frame.getBoundingClientRect()
    return (
      shown(frame) &&
      box.height > 50 &&
      /recaptcha\/(api2|enterprise)\/(anchor|bframe)|hcaptcha\.com|challenges\.cloudflare\.com|arkoselabs|funcaptcha/.test(
        frame.src,
      ) &&
      !/size=invisible/.test(frame.src)
    )
  })

/** The page's sign-in form as names, and where its focused field is on screen. */
export const look = () => {
  const { active, found } = forms()
  const [form] = found
  const at = form && fieldsOf(form).find(([, el]) => el === active)
  const box = at?.[1].getBoundingClientRect()
  return {
    captcha: captcha(),
    sent: state.sent,
    // The form would have put the password in the address, and was stopped.
    stopped: state.stopped,
    waiting: [...state.fields].some((field) => (field.disabled || field.readOnly) && shown(field)),
    fields: form ? fieldsOf(form).map(([name]) => name) : [],
    focus: box ? { height: box.height, width: box.width, x: box.x, y: box.y } : null,
    origin: location.origin,
  }
}

const nameOf = (el) => (el.innerText || el.value || el.getAttribute('aria-label') || el.title || '').trim()

const submitOf = (form, matching) => {
  const near = all(BUTTONS, form.group).filter((el) => !el.disabled && shown(el) && !OTHER_WAY.test(nameOf(el)))
  const likely = near.filter((el) => isLikelyASubmitButton(el, matching))
  const own = (list) => list.find((el) => el.type === 'submit') ?? list[0]
  return own(likely) ?? near.find((el) => el.type === 'submit')
}

/** The form would open a new window at an address with its fields in it, where `arm` cannot stop it. */
const opensAddress = (form, matching) => {
  if (!(form.group instanceof HTMLFormElement)) return false
  const button = submitOf(form, matching)
  const said = (name) => button?.getAttribute(`form${name}`) ?? form.group.getAttribute(name)
  const target = said('target') ?? document.querySelector('base[target]')?.target ?? ''
  return !/^(post|dialog)$/i.test(said('method') ?? '') && !/^(_self|_top|_parent)?$/i.test(target)
}

/**
 * Types `values` ({username?, password?, code?}) into the form's own fields and nothing else.
 * Refuses (`{refused}`) when the page is no longer on `origin`, when a field is gone, or when the
 * form would send over plain http from an https page.
 */
export const fill = ({ origin, values }) => {
  if (location.origin !== origin) return { refused: 'moved' }
  const { found, matching } = forms()
  const wanted = Object.entries(values)
  const form = found.find((one) => wanted.every(([name]) => one[name]))
  if (!form) return { refused: 'no_form' }
  const action = submitOf(form, matching)?.getAttribute('formaction') ?? form.group.getAttribute('action')
  const to = action === null ? null : URL.parse(action, document.baseURI)
  if (location.protocol === 'https:' && to?.protocol === 'http:') return { refused: 'not_secure' }
  if (opensAddress(form, matching)) return { refused: 'not_secure' }
  const boxes = values.code === undefined ? undefined : form.boxes
  if (boxes && boxes.length !== values.code.length) return { refused: 'no_form' }
  arm()
  state.sent = false
  for (const [name, value] of wanted) {
    if (name !== 'username') state.values.push(value)
    const pairs = name === 'code' && boxes ? boxes.map((box, at) => [box, value[at]]) : [[form[name], value]]
    for (const [field, text] of pairs) {
      // A page can swap the field while the ones before it are typed.
      if (!field.isConnected || (name === 'password' && field.type !== 'password')) return { refused: 'no_form' }
      if (name !== 'username') state.fields.add(field)
      type(field, text)
    }
  }
  return { filled: wanted.map(([name]) => name) }
}

/** Presses the form's own button. Without one the worker presses Enter in the last field. */
export const submit = ({ fields, origin }) => {
  if (location.origin !== origin) return { refused: 'moved' }
  // Some forms send themselves once they are full.
  if (state.sent) return { pressed: 'itself' }
  const { found, matching } = forms()
  const form = found.find((one) => fields.every((name) => one[name]))
  if (!form) return { refused: 'no_form' }
  const button = submitOf(form, matching)
  if (button) {
    button.click()
    return { pressed: 'button' }
  }
  form[fields.at(-1)].focus()
  return { pressed: 'enter' }
}

/** Every field of the page that holds one of `values`, wherever the page put it. */
const holding = (values) =>
  all('input, textarea').filter((field) =>
    values.some((value) => value.length > 3 && `${field.value}\n${field.getAttribute('value') ?? ''}`.includes(value)),
  )

/** The page's HTML has one of `values` in it: an attribute, a script, a text. Short ones prove nothing. */
const written = (values) => {
  const long = values.filter((value) => value.length >= 8)
  if (long.length === 0) return false
  const text = document.createElement('i')
  const html = document.documentElement.outerHTML
  return long.some((value) => {
    text.textContent = value
    return [value, text.innerHTML, text.innerHTML.replaceAll('"', '&quot;')].some((way) => html.includes(way))
  })
}

/** Empties the fields a person sees. A hidden one is the site's, for the step it is waiting for. */
export const clear = ({ values }) => {
  const fields = new Set([...state.fields, ...holding(values).filter(shown)])
  for (const field of fields) if (field.isConnected && field.value !== '') type(field, '')
  state.fields.clear()
  return null
}

/** Whether the page still holds what was typed, in the same fields or in others. */
export const holds = ({ values }) =>
  [...state.fields].some((field) => field.isConnected && field.value !== '') || holding(values).length > 0 ||
  written(values)
