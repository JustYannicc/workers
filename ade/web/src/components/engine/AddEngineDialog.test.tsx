// @vitest-environment jsdom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { engineWithId, noteEngineId } from '@/lib/engine-ids'
import { checkEngine, switchEngine } from '@/lib/engine-switch'
import {
  loadSavedEngines,
  pinRawStores,
  type SavedEngine,
  upsertSavedEngine,
} from '@/lib/engines'
import { AddEngineDialog } from './AddEngineDialog'

vi.mock('@/lib/engine-switch', async (actual) => ({
  ...(await actual<typeof import('@/lib/engine-switch')>()),
  checkEngine: vi.fn(),
  switchEngine: vi.fn(async () => undefined),
}))

// biome-ignore lint/suspicious/noExplicitAny: React's act flag
;(globalThis as any).IS_REACT_ACT_ENVIRONMENT = true

const ID = 'ab'.repeat(32)
const office: SavedEngine = {
  id: 'engine-office',
  name: 'Office',
  url: 'wss://office.example',
  token: 'the-offices-token',
  namespace: 'offices-own',
  icon: 'server',
  addedAt: 1,
}

let host: HTMLDivElement
let root: Root

function button(name: string): HTMLButtonElement | undefined {
  return [...document.querySelectorAll('button')].find(
    (b) => b.textContent?.trim() === name,
  )
}

function type(field: string, value: string) {
  const input = document.querySelector<HTMLInputElement>(
    `input[name="engine-${field}"]`,
  )
  if (!input) throw new Error(`no field ${field}`)
  const set = Object.getOwnPropertyDescriptor(
    HTMLInputElement.prototype,
    'value',
  )?.set
  act(() => {
    set?.call(input, value)
    input.dispatchEvent(new Event('input', { bubbles: true }))
  })
}

async function press(name: string) {
  const found = button(name)
  if (!found) throw new Error(`no button ${name}: ${document.body.textContent}`)
  await act(async () => {
    found.click()
    await new Promise((r) => setTimeout(r, 0))
  })
}

const added = () => loadSavedEngines().find((e) => e.id !== office.id)

beforeEach(() => {
  localStorage.clear()
  sessionStorage.clear()
  pinRawStores(localStorage, sessionStorage)
  upsertSavedEngine(office)
  noteEngineId(office, ID)
  vi.mocked(checkEngine).mockReset()
  vi.mocked(switchEngine).mockClear()
  host = document.createElement('div')
  document.body.appendChild(host)
  root = createRoot(host)
  act(() => root.render(<AddEngineDialog open onOpenChange={() => {}} />))
})
afterEach(() => {
  act(() => root.unmount())
  host.remove()
})

describe('an address of an engine that is in the list already', () => {
  beforeEach(async () => {
    vi.mocked(checkEngine).mockResolvedValue({
      ok: true,
      workers: 3,
      engineId: ID,
    })
    type('address', 'wss://other.example')
    await press('Add and switch')
  })

  it('is offered under the address it has, and nothing is added', async () => {
    const said = document.querySelector('[data-add-engine-known]')?.textContent
    expect(said).toContain(
      'This address answers as an engine you have: Office (office.example).',
    )
    expect(said).toContain('Only add it if you know this address.')
    expect(added()).toBeUndefined()
    expect(switchEngine).not.toHaveBeenCalled()
    await press('Switch to Office')
    expect(vi.mocked(switchEngine).mock.lastCall?.[0].saved).toEqual(office)
    expect(added()).toBeUndefined()
  })

  it('never gets a token, key or namespace that was given to the other address', async () => {
    // Whoever answers there may only pass on what the real engine says.
    await press('Add this address too')
    const engine = added()
    expect(engine).toMatchObject({
      name: 'Office (other.example)',
      icon: 'server',
      url: 'wss://other.example',
    })
    expect(engine).not.toHaveProperty('token')
    expect(engine).not.toHaveProperty('namespace')
    for (const [asked] of vi.mocked(checkEngine).mock.calls) {
      expect(asked).not.toHaveProperty('token')
      expect(asked).not.toHaveProperty('namespace')
    }
    expect(vi.mocked(switchEngine).mock.lastCall?.[0].saved).toEqual(engine)
    expect(loadSavedEngines()).toContainEqual(office)
    expect(localStorage.getItem('iii-engine-ids')).not.toContain('token')
  })

  it('keeps a name the person typed', async () => {
    type('name', 'Attic')
    await press('Add and switch')
    await press('Add this address too')
    expect(added()?.name).toBe('Attic')
  })

  it('and another address typed after that is asked anew', () => {
    type('address', 'wss://third.example')
    expect(document.querySelector('[data-add-engine-known]')).toBeNull()
    expect(button('Add and switch')).toBeDefined()
  })
})

it('the engine this ADE runs on is named as that', async () => {
  noteEngineId(undefined, 'cd'.repeat(32))
  vi.mocked(checkEngine).mockResolvedValue({
    ok: true,
    workers: 3,
    engineId: 'cd'.repeat(32),
  })
  type('address', 'ws://other.example:49200')
  await press('Add and switch')
  expect(
    document.querySelector('[data-add-engine-known]')?.textContent,
  ).toContain('This address answers as the engine this ADE runs on.')
  expect(button('Switch to this ADE’s engine')).toBeDefined()
  await press('Add this address too')
  expect(added()?.name).toBe('other.example')
})

it('an engine that proves another id, or none, is added as before', async () => {
  vi.mocked(checkEngine).mockResolvedValue({
    ok: true,
    workers: 1,
    namespace: 'found',
  })
  type('address', 'wss://other.example')
  type('token', 'typed')
  await press('Add and switch')
  expect(added()).toMatchObject({ token: 'typed', namespace: 'found' })
})

it('an engine with another address since is no longer known by its id', () => {
  expect(engineWithId(ID)?.name).toBe('Office')
  upsertSavedEngine({ ...office, url: 'wss://moved.example' })
  expect(engineWithId(ID)).toBeUndefined()
  expect(engineWithId(undefined)).toBeUndefined()
})
