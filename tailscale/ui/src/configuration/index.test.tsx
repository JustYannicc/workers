// @vitest-environment jsdom

import type { ConfigFormProps, ExtensionIii, SettingsFieldProps } from '@iii-dev/console-ui'
import { act, useState, type ButtonHTMLAttributes, type HTMLAttributes, type InputHTMLAttributes, type ReactNode } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, describe, expect, it, vi } from 'vitest'
import schema from '../../../tests/golden/worker-config.json'
import { phaseOf, type RouteState } from '../egress'
import { TailscaleConfigForm } from './index'

;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true

const { pass } = vi.hoisted(() => ({
  pass: ({ children, ...props }: HTMLAttributes<HTMLDivElement>) => <div {...props}>{children}</div>,
}))

vi.mock('@iii-dev/console-ui', () => ({
  Badge: ({ children }: { children: ReactNode }) => <span>{children}</span>,
  Button: ({ children, variant: _variant, size: _size, ...props }: ButtonHTMLAttributes<HTMLButtonElement> & { variant?: string; size?: string }) => (
    <button type="button" {...props}>
      {children}
    </button>
  ),
  Card: pass,
  CardBody: pass,
  CardHeader: pass,
  CodeEditor: ({ id, value, onChange }: { id?: string; value: string; onChange: (next: string) => void }) => (
    <textarea id={id} value={value} onChange={(event) => onChange(event.currentTarget.value)} />
  ),
  Input: ({ onChange, ...props }: Omit<InputHTMLAttributes<HTMLInputElement>, 'onChange'> & { onChange: (next: string) => void }) => (
    <input {...props} onChange={(event) => onChange(event.currentTarget.value)} />
  ),
  Select: ({ id, value }: { id?: string; value?: string }) => <select id={id} value={value ?? ''} onChange={() => {}} />,
  SettingsField: ({ id, field, label, renderControl }: SettingsFieldProps) => (
    <div data-field={field}>
      <label htmlFor={id}>{label}</label>
      {renderControl({ id: id!, name: field })}
    </div>
  ),
  SettingsList: pass,
  SettingsSection: ({ title, children, ...props }: HTMLAttributes<HTMLElement> & { title?: ReactNode }) => (
    <section {...props}>
      <h2>{title}</h2>
      {children}
    </section>
  ),
  StatusDot: () => <span />,
  Switch: (props: InputHTMLAttributes<HTMLInputElement>) => <input type="checkbox" {...props} />,
  Table: pass,
  TableBody: pass,
  TableCell: pass,
  TableFrame: pass,
  TableHead: pass,
  TableHeader: pass,
  TableRow: pass,
  TableViewport: pass,
}))

const value = {
  tailscale_binary: 'tailscale',
  allow_funnel: false,
  egress: {
    check_seconds: 5,
    routes: {
      home: { exit_nodes: ['exit-a'], on_down: 'fail-closed', socks5_port: 1055 },
      office: { exit_nodes: ['exit-b'], on_down: 'fail-over', socks5_port: 1057 },
    },
  },
}

// The worker's answers as its functions shape them (egress::status, egress::exit-nodes::list).
function engine() {
  const call = vi.fn(async (id: string, payload?: Record<string, unknown>) => {
    if (id === 'tailscale::egress::status') {
      return { up: false, state: 'exit_offline', reason: 'exit node `exit-a` is offline', exit_node: { name: 'exit-a', online: false, in_use: false } }
    }
    if (id === 'tailscale::egress::exit-nodes::list') {
      return {
        route: payload?.route,
        exit_nodes: [
          { name: 'exit-a', dns_name: 'exit-a.example.ts.net', addresses: ['100.64.0.1'], online: false, in_use: false },
          { name: 'exit-c', dns_name: 'exit-c.example.ts.net', addresses: ['100.64.0.3'], online: true, in_use: false },
        ],
        reason: null,
      }
    }
    throw new Error(`unexpected ${id}`)
  })
  return { call } as unknown as Pick<ExtensionIii, 'call'> & { call: typeof call }
}

let root: Root | undefined
let host: HTMLElement | undefined

async function mount(extra: Partial<ConfigFormProps> = {}) {
  host = document.body.appendChild(document.createElement('div'))
  root = createRoot(host)
  const onChange = vi.fn()
  const iii = engine()
  function Form() {
    const [draft, setDraft] = useState<ConfigFormProps['value']>(extra.value ?? value)
    return (
      <TailscaleConfigForm id="tailscale" iii={iii} schema={schema} {...extra} value={draft} onChange={(next) => {
        setDraft(next)
        onChange(next)
      }} />
    )
  }
  await act(async () => root!.render(<Form />))
  // Let the routes' reads answer.
  await act(async () => {
    await Promise.resolve()
  })
  return { onChange, iii }
}

function edit(field: string, text: string) {
  const input = host!.querySelector<HTMLInputElement | HTMLTextAreaElement>('#tailscale-setting-' + field)!
  const setter = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(input), 'value')!.set!
  act(() => {
    setter.call(input, text)
    input.dispatchEvent(new Event('input', { bubbles: true }))
  })
  return input
}

function button(label: string) {
  return [...host!.querySelectorAll('button')].find((el) => el.textContent === label)!
}

afterEach(() => {
  act(() => root?.unmount())
  host?.remove()
  root = undefined
})

describe('TailscaleConfigForm', () => {
  it('renders states a newer worker added without claiming to know the cause', () => {
    expect(phaseOf({ state: 'new_phase' } as unknown as RouteState).label).toBe('Unknown state')
  })

  it('lists each route with the exit nodes its own node sees', async () => {
    const { iii } = await mount()
    expect(iii.call).toHaveBeenCalledWith('tailscale::egress::exit-nodes::list', { route: 'home' })
    expect(iii.call).toHaveBeenCalledWith('tailscale::egress::exit-nodes::list', { route: 'office' })
    const home = host!.querySelector<HTMLElement>('[data-route="home"]')!
    expect(home.textContent).toContain('Exit node offline')
    expect(home.textContent).toContain('exit-c.example.ts.net')
  })

  it('Use puts the chosen exit node first through onChange, nothing else', async () => {
    const { onChange, iii } = await mount()
    const use = host!.querySelector<HTMLButtonElement>('[aria-label="Use exit-c for home"]')!
    await act(async () => use.click())
    expect(onChange).toHaveBeenCalledTimes(1)
    const next = onChange.mock.calls[0][0]
    expect(next.egress.routes.home.exit_nodes).toEqual(['exit-c.example.ts.net', 'exit-a'])
    // The rest of the configuration is as it was.
    expect(next.egress.routes.office).toEqual(value.egress.routes.office)
    expect(next.tailscale_binary).toBe('tailscale')
    // The form writes nothing itself: the console's save does.
    expect(iii.call.mock.calls.map(([id]) => id)).not.toContain('configuration::set')
    expect(iii.call.mock.calls.map(([id]) => id)).not.toContain('tailscale::egress::routes::exit-node::set')
  })

  it('the exit node already first reads as chosen', async () => {
    await mount()
    const chosen = host!.querySelector<HTMLButtonElement>('[aria-label="Use exit-a for home"]')!
    expect(chosen.disabled).toBe(true)
    expect(chosen.textContent).toBe('Chosen')
  })

  it("focusField brings the named route's exit nodes into focus", async () => {
    await mount({ focusField: ['egress', 'routes', 'office', 'exit_nodes'] })
    expect((document.activeElement as HTMLElement).dataset.field).toBe('egress.routes.office.exit_nodes')
  })

  it('focusField naming a field inside a route focuses its control', async () => {
    await mount({ focusField: ['egress', 'routes', 'home', 'socks5_port'] })
    expect((document.activeElement as HTMLElement).id).toBe('tailscale-setting-egress-routes-home-socks5_port')
  })

  it('every other setting stays editable', async () => {
    await mount()
    const binary = host!.querySelector<HTMLInputElement>('#tailscale-setting-tailscale_binary')!
    const check = host!.querySelector<HTMLInputElement>('#tailscale-setting-egress-check_seconds')!
    expect(binary.value).toBe('tailscale')
    expect(check.value).toBe('5')
    expect(host!.querySelector('#tailscale-setting-allow_funnel')).not.toBeNull()
  })

  it('retains a trailing comma through the console echo and the next keystroke', async () => {
    const { onChange } = await mount()
    const field = 'egress-routes-home-exit_nodes'
    expect(edit(field, 'exit-a, ').value).toBe('exit-a, ')
    edit(field, 'exit-a, exit-b')
    expect(onChange.mock.lastCall![0].egress.routes.home.exit_nodes).toEqual(['exit-a', 'exit-b'])
  })

  it('chooses a peer once across its host, DNS, and IP aliases', async () => {
    const home = { ...value.egress.routes.home, exit_nodes: ['exit-a', 'EXIT-C', 'exit-c.example.ts.net.', '100.64.0.3'] }
    const { onChange } = await mount({ value: { egress: { routes: { home } } } })
    await act(async () => host!.querySelector<HTMLButtonElement>('[aria-label="Use exit-c for home"]')!.click())
    expect(onChange.mock.lastCall![0].egress.routes.home.exit_nodes).toEqual(['exit-c.example.ts.net', 'exit-a'])
  })

  it('adds a route with a nonempty choice and a free proxy port', async () => {
    const home = { ...value.egress.routes.home, http_port: 1056 }
    const { onChange } = await mount({ value: { egress: { routes: { ...value.egress.routes, home } } } })
    const input = host!.querySelector<HTMLInputElement>('[aria-label="New route name"]')!
    const enterName = (name: string) => act(() => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(input, name)
      input.dispatchEvent(new Event('input', { bubbles: true }))
    })
    for (const invalid of ['home', '2nd', 'a'.repeat(33)]) {
      enterName(invalid)
      expect(button('Add route').disabled).toBe(true)
    }
    enterName('office-2')
    await act(async () => button('Add route').click())
    expect(onChange.mock.lastCall![0].egress.routes['office-2']).toEqual({ exit_nodes: ['office-2'], socks5_port: 1058 })
  })

  it('keeps incomplete and refused values out of the console draft', async () => {
    const { onChange } = await mount()
    for (const [field, raw] of [
      ['egress-check_seconds', '0'], ['egress-mint_every_minutes', '1441'], ['egress-key_expiry_minutes', '-3'],
      ['api-timeout_ms', '1.5'], ['command_timeout_ms', '9007199254740992'], ['default_https_port', '65536'],
      ['egress-routes-home-socks5_port', ''], ['egress-routes-home-socks5_port', '1057'],
      ['egress-routes-home-http_port', '1055'], ['egress-routes-home-exit_nodes', ','],
      ['egress-routes-home-probe_failures', '4294967296'], ['egress-routes-home-tag', 'tag:'],
      ['egress-routes-home-hostname', 'bad host'], ['api-api_key', 'plain'], ['api-body_secrets', 'env://KEY'],
      ['egress-routes-home-auth_key', 'plain'], ['api-oauth_client_secret', 'secret://TEST'],
      ['console_url', 'https://example.org'], ['api-base_url', 'https://example.org'], ['egress-check_url', 'file:///a'],
    ]) {
      expect(edit(field, raw).value).toBe(raw)
      expect(onChange, field).not.toHaveBeenCalled()
    }
    edit('api-api_key', 'secret://TEST')
    expect(onChange.mock.lastCall![0].api.api_key).toBe('secret://TEST')
    edit('api-body_secrets', 'secret://TEST')
    expect(onChange).toHaveBeenCalledTimes(1)
    edit('tailscale_binary', '')
    expect(onChange.mock.lastCall![0]).not.toHaveProperty('tailscale_binary')
  })

  it('never silently clears a guard or applies intermediate JSON', async () => {
    const node_guard = { ports: [443], allow: ['reset'] }
    const { onChange } = await mount({ value: { ...value, node_guard } })
    for (const raw of ['', 'null', '[1]', '{', '{"ports":[65536]}', '{"allow":["unknown"]}', '{"port":[]}']) {
      edit('node_guard', raw)
      expect(button('Apply Node guard').disabled).toBe(true)
    }
    edit('node_guard', '{}')
    expect(onChange).not.toHaveBeenCalled()
    edit('egress-check_seconds', '30')
    expect(onChange.mock.lastCall![0].node_guard).toEqual(node_guard)
    edit('node_guard', '{"ports":[8443],"allow":["reset"]}')
    act(() => button('Apply Node guard').click())
    expect(onChange.mock.lastCall![0].node_guard).toEqual({ ports: [8443], allow: ['reset'] })
  })

  it('requires a policy test array with source strings', async () => {
    const { onChange } = await mount()
    for (const text of ['{}', 'null', '[{"src":1}]']) {
      edit('api-policy_required_tests', text)
      expect(button('Apply Policy required tests').disabled).toBe(true)
    }
    edit('api-policy_required_tests', '[{"src":"test"}]')
    act(() => button('Apply Policy required tests').click())
    expect(onChange.mock.lastCall![0].api.policy_required_tests).toEqual([{ src: 'test' }])
  })
})
