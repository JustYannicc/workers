// @vitest-environment jsdom
// Our build turns the engine switcher off. These prove the CODE PATH is off,
// not just the button: no stored address, direct call or injected page script
// can move this page to another engine, and nothing offers an Add/sign-in.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import {
  __resetSwitchForTests,
  __setReloadForTests,
  getSwitchState,
  switchEngine,
} from './engine-switch'
import {
  __setEngineSwitcherForTests,
  engineSwitcherOn,
} from './engine-switcher'
import {
  activeEngineId,
  activeSavedEngine,
  type EngineChoice,
  engineChoices,
  HOME_ENGINE_ID,
  loadSavedEngines,
  type SavedEngine,
  setActiveEngine,
  upsertSavedEngine,
} from './engines'

// A saved engine an attacker (or an earlier switcher-on session) left behind.
const SAVED: SavedEngine = {
  id: 'engine-elsewhere',
  name: 'Elsewhere',
  url: 'ws://10.0.0.9:49134',
  addedAt: 1,
}
const STORED = JSON.stringify({ engines: [SAVED] })
const FOREIGN: EngineChoice = {
  id: SAVED.id,
  name: SAVED.name,
  address: '10.0.0.9:49134',
  kind: 'remote',
  home: false,
  saved: SAVED,
}

beforeEach(() => {
  localStorage.clear()
  sessionStorage.clear()
  __resetSwitchForTests()
})
afterEach(() => {
  __setEngineSwitcherForTests(null)
  __setReloadForTests(null)
  localStorage.clear()
  sessionStorage.clear()
})

describe('engine switcher off (our build)', () => {
  beforeEach(() => __setEngineSwitcherForTests(false))

  it('boots on the home engine whatever address was stored', () => {
    // A returning guest's browser, or a poked address.
    localStorage.setItem('iii-engines', STORED)
    localStorage.setItem('iii-engine-active', SAVED.id)
    sessionStorage.setItem('iii-engine-active-tab', SAVED.id)
    expect(activeEngineId()).toBe(HOME_ENGINE_ID)
    expect(activeSavedEngine()).toBeUndefined()
  })

  it('keeps no saved engines and offers only the home engine', () => {
    localStorage.setItem('iii-engines', STORED)
    expect(loadSavedEngines()).toEqual([])
    const choices = engineChoices('ws://127.0.0.1:49134')
    expect(choices).toHaveLength(1)
    expect(choices[0]?.home).toBe(true)
  })

  it('a direct setActiveEngine call (injected page script) changes nothing', () => {
    expect(setActiveEngine(SAVED.id)).toBe(false)
    expect(localStorage.getItem('iii-engine-active')).toBeNull()
    expect(sessionStorage.getItem('iii-engine-active-tab')).toBeNull()
    expect(activeEngineId()).toBe(HOME_ENGINE_ID)
  })

  it('cannot add an engine', () => {
    upsertSavedEngine(SAVED)
    expect(localStorage.getItem('iii-engines')).toBeNull()
    expect(loadSavedEngines()).toEqual([])
  })

  it('switchEngine does nothing: no reload, state stays idle', async () => {
    const reload = vi.fn()
    __setReloadForTests(reload)
    await switchEngine(FOREIGN)
    await switchEngine(FOREIGN, { start: true })
    expect(reload).not.toHaveBeenCalled()
    expect(getSwitchState().phase).toBe('idle')
    expect(activeEngineId()).toBe(HOME_ENGINE_ID)
  })
})

describe('engine switcher on (iii build) still works', () => {
  beforeEach(() => __setEngineSwitcherForTests(true))

  it('honours a stored engine and lists it', () => {
    expect(engineSwitcherOn()).toBe(true)
    localStorage.setItem('iii-engines', STORED)
    localStorage.setItem('iii-engine-active', SAVED.id)
    expect(loadSavedEngines()).toHaveLength(1)
    expect(activeEngineId()).toBe(SAVED.id)
    expect(
      engineChoices('ws://127.0.0.1:49134').some((c) => c.id === SAVED.id),
    ).toBe(true)
  })
})
