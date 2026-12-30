import { beforeEach, describe, expect, it, vi } from 'vitest'

const ALL = 'console-sounds'
const CLICKS = 'console-sounds-clicks'
const DONE = 'console-sounds-done'

let kept: Map<string, string>
let sounds: typeof import('./sounds')

/** An engine whose entries start as given; a missing one doesn't exist. */
function engine(values: Record<string, 'on' | 'off' | null>) {
  return {
    values,
    read: vi.fn(async (id: string) =>
      id in values ? { choice: values[id] } : null),
    write: vi.fn(async (id: string, choice: 'on' | 'off' | null) => {
      values[id] = choice
    }),
  }
}
const fresh = () => engine({ [ALL]: null, [CLICKS]: null, [DONE]: null })

async function open(storage: Record<string, string> = {}) {
  kept = new Map(Object.entries(storage))
  vi.stubGlobal('localStorage', {
    getItem: (key: string) => kept.get(key) ?? null,
    setItem: (key: string, value: string) => kept.set(key, value),
  })
  vi.resetModules()
  sounds = await import('./sounds')
}

describe('sounds', () => {
  beforeEach(() => open())

  it('are on until somebody turns them off', async () => {
    await sounds.readSounds(fresh())
    expect(sounds.soundOn('clicks')).toBe(true)
    await sounds.setSound(fresh(), CLICKS, false)
    expect(sounds.soundOn('clicks')).toBe(false)
    expect(sounds.soundOn('done')).toBe(true)
  })

  it('are all off with the main switch, and each keeps its own choice', async () => {
    const shared = fresh()
    await sounds.readSounds(shared)
    await sounds.setSound(shared, DONE, false)
    await sounds.setSound(shared, ALL, false)
    expect([sounds.soundOn('clicks'), sounds.soundOn('done')]).toEqual([false, false])
    await sounds.setSound(shared, ALL, true)
    expect([sounds.soundOn('clicks'), sounds.soundOn('done')]).toEqual([true, false])
  })

  it('bring the old choice of the first browser along, and later ones follow', async () => {
    const shared = fresh()
    await open({ 'iii-ui-sounds-enabled': 'false' })
    expect(sounds.soundOn('clicks')).toBe(false)
    await sounds.readSounds(shared)
    expect(shared.values).toEqual({ [ALL]: null, [CLICKS]: 'off', [DONE]: null })

    await open({ 'iii-ui-sounds-enabled': 'true' })
    await sounds.readSounds(shared)
    expect(shared.write).toHaveBeenCalledTimes(1)
    expect(sounds.soundOn('clicks')).toBe(false)
  })

  it('leave the old bell to its browser until somebody chooses', async () => {
    const shared = fresh()
    await open({ 'iii-completion-bell-enabled': 'false' })
    await sounds.readSounds(shared)
    // Off here, and no other device is silenced by it.
    expect(sounds.soundOn('done')).toBe(false)
    expect(shared.write).not.toHaveBeenCalled()
    // Another choice in this browser doesn't make it one of the person's.
    await sounds.setSound(shared, CLICKS, false)
    expect(shared.values[DONE]).toBeNull()

    shared.values[DONE] = 'on'
    await sounds.readSounds(shared)
    expect(sounds.soundOn('done')).toBe(true)
  })

  it('stay silent until it is known what was chosen', async () => {
    const away = fresh()
    away.read.mockRejectedValue(new Error('timed out'))
    await sounds.readSounds(away)
    expect(sounds.soundOn('clicks')).toBe(false)
    // The engine answers: nobody has chosen, so they are on.
    await sounds.readSounds(fresh())
    expect(sounds.soundOn('clicks')).toBe(true)
  })

  it('take a change back that the engine refused', async () => {
    const shared = fresh()
    await sounds.readSounds(shared)
    shared.write.mockRejectedValueOnce(new Error('no'))
    await expect(sounds.setSound(shared, ALL, false)).rejects.toThrow('no')
    expect(sounds.soundOn('clicks')).toBe(true)
  })

  it('stay in the browser with an ADE worker that has no entries, and go up later', async () => {
    const old = engine({})
    await sounds.readSounds(old)
    // An older ADE worker is an answer too.
    expect(sounds.soundOn('done')).toBe(true)
    await sounds.setSound(old, ALL, false)
    expect(old.write).not.toHaveBeenCalled()
    expect(sounds.soundOn('done')).toBe(false)
    const updated = fresh()
    await sounds.readSounds(updated)
    expect(updated.values[ALL]).toBe('off')
  })

  it('keep a change made while an older answer was on its way', async () => {
    const shared = fresh()
    await sounds.readSounds(shared)
    let answer: (theirs: { choice: null }) => void = () => {}
    shared.read.mockImplementation((id) =>
      id === ALL ? new Promise((resolve) => { answer = resolve }) : Promise.resolve({ choice: null }),
    )
    const reading = sounds.readSounds(shared)
    await sounds.setSound(shared, ALL, false)
    answer({ choice: null })
    await reading
    expect(sounds.soundOn('clicks')).toBe(false)
  })

  it('take anything but on and off for "never chosen"', () => {
    expect(['on', 'off', null, 'loud', true].map(sounds.parseSoundChoice)).toEqual(
      ['on', 'off', null, null, null],
    )
  })

  it('count only entries the ADE worker made', () => {
    const metadata = { iii_console: 'sounds' }
    expect(sounds.isSoundConfiguration({ id: ALL, metadata })).toBe(true)
    expect(sounds.isSoundConfiguration({ id: ALL })).toBe(false)
    expect(sounds.isSoundConfiguration({ id: 'voice', metadata })).toBe(false)
  })
})
