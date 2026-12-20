import type { JsonValue } from '@iii-dev/console-ui'
import { choicesOf, type Draft, draftOf, read, resolve, type Schema, withPath } from './schema'

const reference = /^secret:\/\/[a-zA-Z_][a-zA-Z0-9_.-]{0,127}$/
const secretFields = new Set(['auth_key', 'api_key', 'oauth_client_secret'])
const secretError = 'Use a secret://NAME reference. Leave empty to use the default.'
const limits: Record<string, number> = { uint16: 65535, uint32: 4294967295 }

function validInteger(n: number, schema: Schema) {
  const max = limits[String(schema.format)] ?? Number.MAX_SAFE_INTEGER
  return Number.isSafeInteger(n) && n >= Number(schema.minimum ?? 0) && n <= Number(schema.maximum ?? max)
}

function ports(routes: Draft, udp: boolean) {
  return Object.values(routes).flatMap((route) => {
    const { socks5_port, http_port, wireguard_port } = draftOf(route)
    return (udp ? [wireguard_port] : [socks5_port, http_port]).filter(Boolean)
  })
}

/** Same first proxy port as routes::set. HTTP and SOCKS share a port space. */
export function nextPort(routes: Draft) {
  const taken = new Set(ports(routes, false))
  for (let port = 1055; port <= 65535; port++) {
    if (!taken.has(port)) return port
  }
}

function urlError(key: string, raw: string) {
  let url: URL
  try {
    url = new URL(raw)
  } catch {
    return 'Enter a complete URL.'
  }
  if (key === 'check_url') return url.protocol === 'https:' ? undefined : 'Use HTTPS.'
  if (url.username || url.password || url.pathname !== '/' || url.href.includes('?') || url.href.includes('#')) {
    return 'Use a root URL without credentials, query or fragment.'
  }
  if (key === 'base_url') {
    return url.origin === 'https://api.tailscale.com' ? undefined : 'Use https://api.tailscale.com'
  }
  if (!['http:', 'https:'].includes(url.protocol) || !['127.0.0.1', '[::1]', 'localhost'].includes(url.hostname)) {
    return 'Use a local HTTP or HTTPS console URL.'
  }
}

function textError(key: string, text: string) {
  if (secretFields.has(key) && !reference.test(text)) return secretError
  if (['console_url', 'check_url', 'base_url'].includes(key)) return urlError(key, text)
  if (key === 'tag' && !/^tag:[a-zA-Z][a-zA-Z0-9-]{0,63}$/.test(text)) return 'Use one tag such as tag:egress.'
  if (key === 'hostname' && !/^[a-zA-Z0-9]([a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?$/.test(text)) return 'Use a DNS label.'
  if (key === 'account' && !/^[a-z0-9][a-z0-9-]{0,31}$/.test(text)) return 'Use a connected account name.'
  if (key === 'tailnet' && (!/^[a-zA-Z0-9_.@:-]{1,256}$/.test(text) || text === '.' || text === '..')) {
    return 'Enter a tailnet name or a dash.'
  }
}

function relatedError(key: string, next: Draft) {
  const api = draftOf(next.api)
  if (key === 'oauth_client_secret' || key === 'oauth_client_id') {
    if (api.oauth_client_secret && !String(api.oauth_client_id ?? '').trim()) return 'Set the client ID before the secret.'
  }
  if (['body_secrets', 'api_key', 'oauth_client_secret'].includes(key) && Array.isArray(api.body_secrets)) {
    if (api.body_secrets.some((ref) => ref === api.api_key || ref === api.oauth_client_secret)) {
      return 'The worker’s own credentials cannot be body secrets.'
    }
  }
  const egress = draftOf(next.egress)
  const routes = draftOf(egress.routes)
  if (key.endsWith('_port')) {
    const assigned = ports(routes, key === 'wireguard_port')
    if (assigned.length !== new Set(assigned).size) return 'That port is already assigned.'
  }
  if (egress.check_url === '' && Object.values(routes).some((route) => Number(draftOf(route).probe_seconds) > 0)) {
    return 'Set a check URL before enabling probes.'
  }
}

function jsonError(key: string, value: JsonValue, field: Schema, root: Schema) {
  if (key === 'node_guard') {
    if (!value || typeof value !== 'object' || Array.isArray(value)) return 'Enter a guard object. Use {} to refuse all changes.'
    const guard = draftOf(value)
    const properties = field.properties as Record<string, Schema>
    if (Object.keys(guard).some((name) => !Object.hasOwn(properties, name))) return 'Use only ports and allow.'
    const actions = choicesOf(resolve(properties.allow.items, root).schema)
    if (guard.allow !== undefined && (!Array.isArray(guard.allow) || guard.allow.some((a) => typeof a !== 'string' || !actions.includes(a)))) {
      return 'Use a list of known node actions.'
    }
    if (guard.ports !== undefined && (!Array.isArray(guard.ports) || guard.ports.some((p) => typeof p !== 'number' || !validInteger(p, properties.ports.items as Schema)))) {
      return 'Use a list of whole port numbers from 0 to 65535.'
    }
  } else if (key === 'policy_required_tests') {
    if (!Array.isArray(value) || value.some((entry) => typeof draftOf(entry).src !== 'string')) {
      return 'Enter an array of policy tests, each with a string src.'
    }
  }
}

type Parsed = { value?: JsonValue; error?: string }

/** An incomplete edit stays in the control. Only accepted values reach the console draft. */
export function parseField(raw: string, kind: string, field: Schema, root: Schema, path: string[], current: JsonValue): Parsed {
  const key = path[path.length - 1]
  const text = raw.trim()
  let value: JsonValue | undefined
  if (kind === 'json') {
    try {
      value = JSON.parse(text) as JsonValue
    } catch {
      return { error: 'Enter complete JSON before applying.' }
    }
    const error = jsonError(key, value, field, root)
    if (error) return { error }
  } else if (kind === 'number') {
    if (!text && key === 'socks5_port') return { error: 'A SOCKS5 port is required.' }
    if (text) {
      value = Number(text)
      if (!/^\d+$/.test(text) || !validInteger(value, field)) return { error: 'Enter a whole number within the allowed range.' }
    }
  } else if (kind === 'words') {
    value = text.split(',').map((item) => item.trim()).filter(Boolean)
    if (value.length < Number(field.minItems ?? 0)) return { error: 'Choose at least one exit node.' }
    if (key === 'body_secrets' && value.some((ref) => typeof ref !== 'string' || !reference.test(ref))) return { error: secretError }
  } else if (text) {
    const error = textError(key, text)
    if (error) return { error }
    value = text
  }
  return { value, error: relatedError(key, withPath(current, path, value)) }
}
