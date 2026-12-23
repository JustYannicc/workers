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
const state = (globalThis.__iiiTyped ??= {
  armed: false,
  /** The form the person was offered logins at, and that offer's token, until something is typed. */
  clicked: undefined,
  /** Where a password or code was typed; `touched` has the user's field too. */
  fields: new Set(),
  /** The form filled last, and every field that was in view by then. */
  filled: undefined,
  seen: new Set(),
  sent: false,
  stopped: false,
  touched: new Set(),
  typed: {},
  values: [],
})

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

/**
 * An address the login would go to unprotected: over http, but for a page of this machine that
 * sends it to this machine.
 */
const plain = (address) => {
  const to = URL.parse(address ?? '', document.baseURI)
  return to?.protocol === 'http:' && !(location.protocol === 'http:' && to.hostname === location.hostname)
}

const arm = () => {
  if (state.armed) return
  state.armed = true
  window.addEventListener('submit', (event) => {
    state.sent = true
    // Whatever sends it, and wherever that points by now.
    const said = (name) => event.submitter?.getAttribute(`form${name}`) ?? event.target.getAttribute(name)
    const holds = [...(event.target.elements ?? [])].some((field) => state.fields.has(field) && field.value !== '')
    if (holds && plain(said('action'))) {
      event.preventDefault()
      event.stopImmediatePropagation()
      state.stopped = true
    }
  }, true)
  // A form without `method="post"` that no page script takes over would send the password in the
  // address, and so into the history and every log on the way.
  globalThis.navigation?.addEventListener('navigate', (event) => {
    // The second: a page script that sends the form by itself, which no `submit` tells of.
    const carried = event.formData && [...event.formData.values()].some((given) => state.values.includes(given))
    if (event.cancelable && (inAddress(event.destination.url) || (carried && plain(event.destination.url)))) {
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

/**
 * What is left in view of an element's box, or none: an ancestor may show no more than its own box,
 * as around a form whose steps slide. In one that scrolls down it can be brought into view, so from
 * there on that one's height counts. Sideways it cannot: that is where a next step or a trap lies.
 */
const inView = (el, box) => {
  let { bottom, left, right, top } = box
  let { position } = getComputedStyle(el)
  for (let up = el.parentElement ?? el.getRootNode().host; up && up !== document.body; up = up.parentElement ?? up.getRootNode().host) {
    if (position === 'fixed') break
    const style = getComputedStyle(up)
    // An absolute element is cut off only by an ancestor it is placed in.
    if (position === 'absolute' && style.position === 'static') continue
    position = style.position
    const edge = up.getBoundingClientRect()
    if (style.overflowX !== 'visible') [left, right] = [Math.max(left, edge.left), Math.min(right, edge.right)]
    if (/auto|scroll/.test(style.overflowY) && up.scrollHeight > up.clientHeight) [top, bottom] = [edge.top, edge.bottom]
    else if (style.overflowY !== 'visible') [top, bottom] = [Math.max(top, edge.top), Math.min(bottom, edge.bottom)]
    if (right - left < 2 || bottom - top < 2) return undefined
  }
  return { bottom, left, right }
}

/** Whether a person can see the element and reach it: in view of layout, not merely in the tree. */
const shown = (el) => {
  const box = el.getBoundingClientRect()
  if (box.width < 2 || box.height < 2) return false
  if (!el.checkVisibility({ opacityProperty: true, visibilityProperty: true })) return false
  const left = inView(el, box)
  // Not left of the page or above its top, where no scrolling reaches it.
  if (left === undefined || left.right + window.scrollX <= 0 || left.bottom + window.scrollY <= 0) return false
  if (left.left < window.innerWidth) return true
  // Past the right edge. Where the page cuts that off it is the next step of a form that slides.
  // Else the page is wider than the window, as on a phone: a text field out there may be a trap, a
  // password field or a button is none.
  const cutOff = [document.documentElement, document.body].some(
    (page) => page && /hidden|clip/.test(getComputedStyle(page).overflowX),
  )
  return !cutOff && !(el instanceof HTMLInputElement && TEXT.has(el.type))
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

const nameOf = (el) => (el.innerText || el.value || el.getAttribute('aria-label') || el.title || '').trim()

/** What a sign-in button says, in the languages of the classifier we know. */
const SIGN_IN =
  /sign ?in|logg? ?inn?\b|log ?ind\b|submit|continue|\bnext\b|verder|volgende|suivant|siguiente|avanti|próximo|nästa|\bneste\b|\bnæste\b|dalej|次へ|下一步|anmeld|einlogg|weiter|fortfahren|absenden|se connecter|connexion|continuer|valider|acced|iniciar|ingresar|continua|\bentrar\b|inloggen|logga in|kirjaudu|zaloguj|přihlás|prihlás|bejelentkez|giriş|войти|вход|увійти|ログイン|サインイン|登录|登入|로그인/iu
/** A button that leaves the form, goes on without a login, or is for a forgotten password. */
const NOT_SENDING =
  /cancel|abbrech|annul|avbryt|anuluj|zrušit|отмена|キャンセル|取消|취소|\bback\b|zurück|retour|voltar|volver|terug|\bclose\b|schließ|fermer|fechar|cerrar|\breset\b|forgot|\blost\b|vergessen|vergeten|oubli|dimentic|esquec|olvid|glemt|glömt|unohd|zapomn|zabudn|elfelejt|unuttu|забыл|забули|忘|잊|\bguest\b|\bgast\b|invité|invitado|visitante|ospite/iu
const ASKS_CODE = /(send|get|receive|email|text|receber|recibir|enviar|recevoir|envoyer|anfordern|zusenden).{0,12}(code|c[oó]d)|code.{0,8}(senden|anfordern|zusenden)/iu
/** A button that shows or hides the password, by what it says and by what the page calls it. */
const REVEAL =
  /\b(show|hide|reveal|view|unmask|toggle)\b|visib|anzeigen|einblenden|ausblenden|verbergen|afficher|masquer|mostrar|ocultar|mostra|nascondi|👁|🙈/iu
/** A button that names the password does something with it, unless it says that it signs in. */
const PASSWORD =
  /pass(word|wort|code|phrase)|kennwort|mot de passe|contrase|contrasinal|senha|palavra.passe|wachtwoord|lösenord|adgangskode|passord|salasana|hasło|heslo|parola|şifre|пароль|密码|密碼|パスワード|비밀번호/iu
const REVEAL_MARK = /(show|hide|toggle|reveal|view|see).{0,3}(pass|pw)|pass(word)?.{0,3}(show|hide|toggle|reveal|view|visib|eye)|\beye\b|visibility/i

const saidBy = (el) => `${nameOf(el)} ${el.getAttribute('aria-label') ?? ''} ${el.title}`

/** The button that shows the password, as far as it can be told. */
const reveals = (el) => {
  const marks = `${el.id} ${el.getAttribute('class') ?? ''} ${el.getAttribute('data-testid') ?? ''}`
  if (el.hasAttribute('aria-pressed') || el.getAttribute('role') === 'switch') return true
  return !SIGN_IN.test(nameOf(el)) && (REVEAL.test(saidBy(el)) || REVEAL_MARK.test(marks))
}

/** It names the password and does not say that it signs in: it may show it, or be the one that sends it. */
const namesPassword = (el) => !SIGN_IN.test(nameOf(el)) && PASSWORD.test(saidBy(el))

/** A button that could send a form. One without a name may be anything, unless it says it submits. */
const sends = (el) => {
  const name = nameOf(el)
  if (reveals(el) || namesPassword(el)) return false
  return name !== '' || el.getAttribute('type') === 'submit' || el.type === 'image'
}

/** The form, or for loose inputs the nearest ancestor that also holds a button that could send them. */
const groupOf = (input) => {
  if (input.form) return input.form
  let el = input
  while (el.parentElement && el.parentElement !== document.body) {
    el = el.parentElement
    if ([...el.querySelectorAll(BUTTONS)].some(sends)) return el
  }
  return el
}

const autocomplete = (el, token) =>
  (el.getAttribute('autocomplete') ?? '').toLowerCase().split(/\s+/).includes(token)

/**
 * The sign-in fields of one group: at most one of each. `unclear` says why nothing may be typed here:
 * it is not certain where the password goes (`password`), or the form asks for more than a login
 * holds (`more`). The person types it then.
 */
const classify = (group, inputs, matching) => {
  const analysis = new FormAnalyzer(group, null, inputs[0], matching)
  const { isHybrid, isLogin, isSignup } = analysis
  // A code asked for one digit to a box.
  const boxes = inputs.filter((input) => input.maxLength === 1)
  if (boxes.length >= 4 && boxes.length <= 8) {
    return { boxes, code: boxes[0], group, password: undefined, unclear: null, username: undefined }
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
  const form = { code: codes[0], group, password, username: codes.length > 0 && !password ? undefined : username }
  const others = inputs.filter((input) => !fieldsOf(form).some(([, el]) => el === input))
  const more = (codes.length === 0 || password !== undefined) && others.some((input) => input.value === '')
  const unsure =
    current.length > 1 ||
    (password !== undefined && password.type !== 'password') ||
    others.some((input) => autocomplete(input, 'current-password'))
  return { ...form, unclear: unsure ? 'password' : more ? 'more' : null }
}

/**
 * The page's sign-in forms, and the `form` meant: the one with the focus, else the only one with a
 * password, else the only one. `unclear` is `several` when more than one could be meant.
 *
 * Between a pick and the first field typed, only the form the person clicked in is meant, wherever
 * the focus went. Once a form was filled, the next step is that form, or one of fields that were
 * filled or not there before: never another form of the page that was there all along. `anew`: the
 * person is at a form now, and neither counts any more.
 */
const forms = (anew = false) => {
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
  if (state.clicked && !anew) {
    const form = found.find(({ group }) => group === state.clicked.group)
    return { active, form, matching, unclear: form?.unclear ?? null }
  }
  const next = ([, el]) => state.touched.has(el) || !state.seen.has(el)
  const possible =
    state.filled && !anew ? found.filter((form) => form.group === state.filled || fieldsOf(form).every(next)) : found
  const at = possible.find((form) => fieldsOf(form).some(([, el]) => el === active) || form.boxes?.includes(active))
  const asking = possible.filter((form) => form.password)
  const meant = at ? [at] : asking.length > 0 ? asking : possible
  return { active, form: meant[0], matching, unclear: meant.length > 1 ? 'several' : (meant[0]?.unclear ?? null) }
}

const PARTS = ['username', 'password', 'code']
const fieldsOf = (form) => PARTS.flatMap((name) => (form[name] ? [[name, form[name]]] : []))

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

/**
 * The page's sign-in form as names, and where its focused field is on screen. `pick`, a token: the
 * person is offered logins for the form they are at, which `fill` is then held to. Asked while they
 * are at none, as by a second view that opens the tab, it leaves an earlier offer as it is.
 */
export const look = (asked) => {
  const { active, form, unclear } = forms(asked?.pick !== undefined)
  const at = form && fieldsOf(form).find(([, el]) => el === active)
  if (asked?.pick !== undefined && at) {
    state.clicked = { group: form.group, token: asked.pick }
    state.filled = undefined
    // What an earlier pick filled is no step of this one.
    state.touched.clear()
  }
  const box = at?.[1].getBoundingClientRect()
  return {
    captcha: captcha(),
    clicked: state.clicked?.token ?? null,
    sent: state.sent,
    // The form would have put the password in the address, and was stopped.
    stopped: state.stopped,
    // A field that was filled in is still there, as a form that is checking it or one that is not
    // taken for a sign-in any more.
    waiting: [...state.touched].some((field) => field.isConnected && shown(field)),
    fields: form ? fieldsOf(form).map(([name]) => name) : [],
    focus: box ? { height: box.height, width: box.width, x: box.x, y: box.y } : null,
    origin: location.origin,
    providers: at ? PROVIDERS.filter(buttonFor) : [],
    unclear,
  }
}

const PROVIDERS = [
  'Google', 'Apple', 'Microsoft', 'GitHub', 'GitLab', 'Facebook', 'Amazon', 'Discord', 'Slack', 'LinkedIn', 'Okta', 'X',
]
const NOT_SIGN_IN = /sign ?up|regist|create|google play|app store|(apple|google|amazon) ?pay|download|forgot|follow/i

/** Google draws its button in a frame of its own. */
const GOOGLE_FRAME = 'iframe[src^="https://accounts.google.com/gsi/button"]'

/** The page's own button that signs in with `provider`, when there is exactly one. */
const buttonFor = (provider) => {
  const framed = provider === 'Google' ? all(GOOGLE_FRAME).filter(shown) : []
  if (framed.length > 0) return framed.length === 1 ? framed[0] : undefined
  const name = new RegExp(`(^|[^\\p{L}\\p{N}])${provider === 'X' ? '(x|twitter)' : provider}($|[^\\p{L}\\p{N}])`, 'iu')
  const fits = all(`${BUTTONS}, a[href]`).filter((el) => {
    const said = (nameOf(el) || (el.querySelector('img[alt]')?.alt ?? '')).replaceAll(/[\s-]+/g, ' ').trim()
    if (el.disabled || said.length > 60 || !name.test(said) || NOT_SIGN_IN.test(said) || !shown(el)) return false
    // A name alone is a sign-in on a button. On a link it is the site's own page there, and "X" closes.
    const bare = provider !== 'X' && !el.matches('a[href]') && said.toLowerCase() === provider.toLowerCase()
    return SIGN_IN.test(said) || bare
  })
  const outer = fits.filter((el) => !fits.some((other) => other !== el && other.contains(el)))
  return outer.length === 1 ? outer[0] : undefined
}

/**
 * Where to click the page's own button for signing in with `provider`: the worker clicks it as a
 * person does, since a page may ignore a script's click and a frame's button gets none.
 */
export const press = ({ origin, provider }) => {
  if (location.origin !== origin) return { refused: 'moved' }
  const button = buttonFor(provider)
  if (!button) return { refused: 'no_form' }
  button.scrollIntoView({ behavior: 'instant', block: 'nearest' })
  const box = button.getBoundingClientRect()
  const [x, y] = [box.x + box.width / 2, box.y + box.height / 2]
  // Something lies over it, such as a cookie notice.
  if (!button.contains(button.getRootNode().elementFromPoint(x, y))) return { refused: 'no_form' }
  return { at: { height: box.height, width: box.width, x: box.x, y: box.y } }
}

/** "Continue with Binance": with another account, unless it is with what this form asks for. */
const WITH = /\b(with|mit|avec|con|(?<!\.)com|met|med|via)\b/i
const WITH_THIS = /mail|user|phone|account|konto|compte|cuenta|conta|benutzer|usuario|usuário|gebruiker|credential|identif|\bid\b/i
const withAnother = (name) => WITH.test(name) && !WITH_THIS.test(name) && !PASSWORD.test(name)

/** A button that does something else than send this form. */
const elsewhere = (el, form) => {
  const name = nameOf(el)
  return OTHER_WAY.test(name) || withAnother(name) || NOT_SENDING.test(name) || (form.password !== undefined && ASKS_CODE.test(name))
}

/** The form's own button, or none when it is not certain which that is: never just one that is left. */
const submitOf = (form, matching) => {
  const inSight = all(BUTTONS, form.group).filter((el) => shown(el) && !elsewhere(el, form))
  const near = inSight.filter((el) => !el.disabled && sends(el))
  const saying = near.filter((el) => SIGN_IN.test(nameOf(el)))
  if (saying.length === 1) return saying[0]
  // The right one may be one of these, which are not pressed.
  if (inSight.some((el) => !reveals(el) && (namesPassword(el) || (el.disabled && SIGN_IN.test(nameOf(el)))))) return undefined
  const likely = near.filter((el) => isLikelyASubmitButton(el, matching))
  const own = (list) => list.find((el) => el.type === 'submit') ?? list[0]
  const button = own(likely)
  if (button) return button
  if (form.group instanceof HTMLFormElement) return near.find((el) => el.type === 'submit')
  // Outside a form every plain button calls itself "submit": only one that leaves no doubt.
  if (near.length === 1) return near[0]
  const named = near.filter((el) => el.getAttribute('type') === 'submit' || SIGN_IN.test(nameOf(el)))
  return named.length === 1 ? named[0] : undefined
}

/** What Enter presses in a form: the browser takes its first submit button, whatever that says. */
const onEnter = (form) =>
  form.group instanceof HTMLFormElement
    ? // Also one that stands elsewhere on the page and names the form.
      all('button, input').find((el) => el.form === form.group && /^(submit|image)$/.test(el.type))
    : undefined

/** The form would open a new window at an address with its fields in it, where `arm` cannot stop it. */
const opensAddress = (form, matching) => {
  if (!(form.group instanceof HTMLFormElement)) return false
  // Through its button, or without one.
  return [submitOf(form, matching) ?? onEnter(form), undefined].some((button) => {
    const said = (name) => button?.getAttribute(`form${name}`) ?? form.group.getAttribute(name)
    const target = said('target') ?? document.querySelector('base[target]')?.target ?? ''
    return !/^(post|dialog)$/i.test(said('method') ?? '') && !/^(_self|_top|_parent)?$/i.test(target)
  })
}

/** The form would send the login unprotected, as it stands now. */
const notSecure = (form, matching) => {
  const button = submitOf(form, matching) ?? onEnter(form)
  const actions = [button?.getAttribute('formaction'), form.group.getAttribute('action')]
  return actions.some(plain) || opensAddress(form, matching)
}

/**
 * Types `values` ({username?, password?, code?}) into the form's own fields and nothing else.
 * Refuses (`{refused}`) when the page is no longer on `origin`, when a field is gone, when it is
 * unclear which field is which, or when the form would send over plain http from an https page.
 * `offer`: the token of the pick this is the first step of.
 */
export const fill = ({ offer, origin, values }) => {
  if (location.origin !== origin) return { refused: 'moved' }
  if (offer !== undefined && state.clicked?.token !== offer) return { refused: 'no_form' }
  const { form, matching, unclear } = forms()
  const wanted = PARTS.filter((name) => values[name] !== undefined).map((name) => [name, values[name]])
  if (unclear) return { refused: unclear }
  if (!form || !wanted.every(([name]) => form[name])) return { refused: 'no_form' }
  if (notSecure(form, matching)) return { refused: 'not_secure' }
  const boxes = values.code === undefined ? undefined : form.boxes
  if (boxes && boxes.length !== values.code.length) return { refused: 'no_form' }
  arm()
  state.sent = state.stopped = false
  state.typed = values
  state.clicked = undefined
  state.filled = form.group
  state.seen = new Set(all('input').filter(shown))
  for (const [name, value] of wanted) {
    if (name !== 'username') state.values.push(value)
    const pairs = name === 'code' && boxes ? boxes.map((box, at) => [box, value[at]]) : [[form[name], value]]
    for (const [field, text] of pairs) {
      // A page can swap the field while the ones before it are typed.
      if (!field.isConnected) return { refused: 'no_form' }
      if (name === 'password' && (field.type !== 'password' || !shown(field))) return { refused: 'password' }
      state.touched.add(field)
      if (name !== 'username') state.fields.add(field)
      type(field, text)
    }
  }
  return { filled: wanted.map(([name]) => name) }
}

/** Whether the field holds what was typed. A page may write a user its own way, never a password. */
const asTyped = (form, name) => {
  const wanted = state.typed[name] ?? ''
  const plain = (text) => text.toLowerCase().replaceAll(/[^\p{L}\p{N}]/gu, '')
  if (name === 'username') return plain(form.username.value) === plain(wanted)
  if (name === 'code') {
    // Some pages set the digits in groups.
    const held = form.boxes ? form.boxes.map((box) => box.value).join('') : form.code.value
    return held.replaceAll(/[\s-]/g, '') === wanted
  }
  return form.password.value === wanted
}

/** The password stands in a field that shows it. */
const exposed = () =>
  state.typed.password !== undefined &&
  holding([state.typed.password]).some((field) => field.type !== 'password' && shown(field))

/** Presses the form's own button. Without one the worker presses Enter in the last field. */
export const submit = ({ fields, origin }) => {
  if (location.origin !== origin) return { refused: 'moved' }
  // Some forms send themselves once they are full.
  if (state.sent) return { pressed: 'itself' }
  const { form, matching, unclear } = forms()
  if (unclear) return { refused: unclear }
  if (!form || !fields.every((name) => form[name])) return { refused: 'no_form' }
  if (exposed() || !fields.every((name) => asTyped(form, name))) return { refused: 'changed' }
  // Once more: a button may only now be switched on, or point elsewhere.
  if (notSecure(form, matching)) return { refused: 'not_secure' }
  const button = submitOf(form, matching)
  if (button) {
    button.click()
    return { pressed: 'button' }
  }
  const first = onEnter(form)
  if (first && (reveals(first) || elsewhere(first, form))) {
    // Enter would press that one. The form goes without a button.
    form.group.requestSubmit()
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
  state.touched.clear()
  state.typed = {}
  return null
}

/** Whether the page still holds what was typed, in the same fields or in others. */
export const holds = ({ values }) =>
  [...state.fields].some((field) => field.isConnected && field.value !== '') || holding(values).length > 0 ||
  written(values)
