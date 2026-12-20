// What the page and the settings form share about egress routes: the worker's answers, the
// state in words, and where a route's exit nodes are set.

export type Phase = 'needs_account' | 'not_set_up' | 'starting' | 'exit_offline' | 'probe_failed' | 'up'

export type RouteState = {
  up: boolean
  state: Phase
  reason?: string | null
  reason_code?: string | null
  account?: string | null
  exit_node: { name: string; online: boolean; in_use: boolean }
}

/** A peer of the route's own node that offers itself as an exit node (`egress::exit-nodes::list`). */
export type ExitPeer = { name: string; dns_name: string; addresses: string[]; online: boolean; in_use: boolean }

export type RouteExits = { exit_nodes: ExitPeer[]; reason?: string | null }

const PHASE: Record<Phase, { label: string; variant: 'ok' | 'warn' | 'default' | 'alert' }> = {
  up: { label: 'Up', variant: 'ok' },
  starting: { label: 'Starting', variant: 'default' },
  exit_offline: { label: 'Exit node offline', variant: 'warn' },
  probe_failed: { label: 'Exit node passes no traffic', variant: 'warn' },
  not_set_up: { label: 'Not set up', variant: 'alert' },
  needs_account: { label: 'Tailscale not connected', variant: 'alert' },
}

export function phaseOf(state: RouteState | null) {
  if (!state) return { label: 'Not read yet', variant: 'default' as const }
  return Object.hasOwn(PHASE, state.state) ? PHASE[state.state] : { label: 'Unknown state', variant: 'warn' as const }
}

/** Whether a route's exit-node name (host name, MagicDNS name or address) names this peer. */
export function names(peer: ExitPeer, wanted: string): boolean {
  const name = wanted.trim().replace(/\.$/, '').toLowerCase()
  const dns = peer.dns_name.replace(/\.$/, '').toLowerCase()
  return name !== '' && [peer.name, dns, dns.split('.')[0], ...peer.addresses].some(
    (alias) => alias.replace(/\.$/, '').toLowerCase() === name,
  )
}

/** The configuration path of a route's exit nodes. */
export function exitNodesPath(route: string): string[] {
  return ['egress', 'routes', route, 'exit_nodes']
}

/**
 * The console's settings link to a field of this worker's configuration:
 * `#/configuration/workers/<configurationId>/<fieldPath…>`, each segment URI-encoded.
 */
export function settingsHash(configurationId: string, fieldPath: readonly string[]): string {
  return `#/configuration/workers/${[configurationId, ...fieldPath].map(encodeURIComponent).join('/')}`
}

/** `exitNode` first, the route's other exit nodes after it in their order. */
export function chooseFirst(exitNodes: readonly string[], peer: ExitPeer): string[] {
  const chosen = (peer.dns_name || peer.name).trim().replace(/\.$/, '')
  return [chosen, ...exitNodes.filter((node) => !names(peer, node))]
}

/** The element a dotted configuration path names inside `container`, else its nearest named parent's. */
export function fieldElement(container: ParentNode, path: readonly string[]): HTMLElement | null {
  for (let end = path.length; end > 0; end -= 1) {
    const field = path.slice(0, end).join('.')
    const found = [...container.querySelectorAll<HTMLElement>('[data-field]')].find((el) => el.dataset.field === field)
    if (found) return found
  }
  return null
}

/** Scrolls `el` into view and focuses it, or the first control inside it. */
export function bringIntoFocus(el: HTMLElement): void {
  el.scrollIntoView?.({ block: 'center' })
  const focusable = el.matches('input, select, textarea, button, [tabindex]')
    ? el
    : (el.querySelector<HTMLElement>('input, select, textarea, button, [tabindex]') ?? el)
  focusable.focus({ preventScroll: true })
}
