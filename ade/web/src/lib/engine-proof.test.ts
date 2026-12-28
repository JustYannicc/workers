// @vitest-environment node
import { beforeAll, describe, expect, it } from 'vitest'
import { provenEngineId } from './engine-proof'

const text = new TextEncoder()
const base64 = (bytes: ArrayBuffer | Uint8Array) =>
  Buffer.from(bytes as Uint8Array).toString('base64')

async function engine() {
  const keys = (await crypto.subtle.generateKey('Ed25519', true, [
    'sign',
    'verify',
  ])) as CryptoKeyPair
  const raw = await crypto.subtle.exportKey('raw', keys.publicKey)
  const digest = await crypto.subtle.digest('SHA-256', raw)
  const id = Buffer.from(digest).toString('hex')
  const prove = async (
    challenge: string,
    prefix = 'iii-engine-identity-v1\n',
  ) =>
    ({
      id,
      public_key: base64(raw),
      signature: base64(
        await crypto.subtle.sign(
          'Ed25519',
          keys.privateKey,
          Buffer.concat([
            text.encode(prefix),
            Buffer.from(challenge, 'base64'),
          ]),
        ),
      ),
    }) as Record<string, unknown>
  return { id, prove }
}

const asked = (payload: unknown) => (payload as { challenge: string }).challenge

describe('an engine proves which one it is', () => {
  let a: Awaited<ReturnType<typeof engine>>
  let b: typeof a
  beforeAll(async () => {
    a = await engine()
    b = await engine()
  })

  it('by signing bytes that are new each time', async () => {
    const seen: string[] = []
    const call = (id: string, payload: unknown) => {
      expect(id).toBe('engine::identity::prove')
      seen.push(asked(payload))
      return a.prove(asked(payload))
    }
    expect(await provenEngineId(call)).toBe(a.id)
    expect(await provenEngineId(call)).toBe(a.id)
    expect(new Set(seen).size).toBe(2)
    expect(Buffer.from(seen[0], 'base64')).toHaveLength(32)
  })

  it.each<[string, (challenge: string) => Promise<unknown>]>([
    ['an old answer', () => a.prove(base64(new Uint8Array(32)))],
    [
      'another engine’s id',
      async (challenge) => ({ ...(await b.prove(challenge)), id: a.id }),
    ],
    [
      'another engine’s id and key',
      async (challenge) => ({
        ...(await a.prove(challenge)),
        signature: (await b.prove(challenge)).signature,
      }),
    ],
    ['a signature for something else', (c) => a.prove(c, 'something-else\n')],
    [
      'an id without a signature',
      async (challenge) => ({
        ...(await a.prove(challenge)),
        signature: undefined,
      }),
    ],
    ['no answer', async () => null],
    ['not base64', async () => ({ id: a.id, public_key: '%', signature: '%' })],
    [
      'an engine without the function',
      () => Promise.reject(new Error('FUNCTION_NOT_FOUND')),
    ],
  ])('and %s says nothing', async (_, answer) => {
    const call = (_id: string, payload: unknown) => answer(asked(payload))
    expect(await provenEngineId(call)).toBeUndefined()
  })
})
