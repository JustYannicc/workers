/**
 * Which engine answers here: an id it keeps through an update and a move,
 * proven with a signature over random bytes of ours.
 *
 * It says that whoever answers can reach that engine now, and no more: a
 * server in between can hand the bytes on. So it is good for "you have this
 * one already", and never a reason to give an address a token, a sign-in or
 * anything else that was given to another one.
 */

const PROVE_FN = 'engine::identity::prove'
/** What the engine signs before the random bytes. */
const PREFIX = new TextEncoder().encode('iii-engine-identity-v1\n')

function toBase64(bytes: Uint8Array): string {
  return btoa(String.fromCharCode(...bytes))
}

function fromBase64(text: unknown): Uint8Array<ArrayBuffer> | undefined {
  if (typeof text !== 'string') return undefined
  try {
    return Uint8Array.from(atob(text), (c) => c.charCodeAt(0))
  } catch {
    return undefined
  }
}

/**
 * The id of the engine behind `call`, once it has proven it. `undefined` for
 * an engine without one, a proof that isn't right, and a browser that can't
 * check it.
 */
export async function provenEngineId(
  call: (functionId: string, payload: unknown) => Promise<unknown>,
): Promise<string | undefined> {
  const subtle = globalThis.crypto?.subtle
  if (!subtle) return undefined
  try {
    const challenge = crypto.getRandomValues(new Uint8Array(32))
    const proof = (await call(PROVE_FN, {
      challenge: toBase64(challenge),
    })) as { id?: unknown; public_key?: unknown; signature?: unknown } | null
    const key = fromBase64(proof?.public_key)
    const signature = fromBase64(proof?.signature)
    if (!key || !signature || typeof proof?.id !== 'string') return undefined
    const digest = new Uint8Array(await subtle.digest('SHA-256', key))
    const id = [...digest].map((b) => b.toString(16).padStart(2, '0')).join('')
    if (id !== proof.id) return undefined
    const signed = new Uint8Array([...PREFIX, ...challenge])
    const verify = await subtle.importKey('raw', key, 'Ed25519', false, [
      'verify',
    ])
    return (await subtle.verify('Ed25519', verify, signature, signed))
      ? id
      : undefined
  } catch {
    return undefined
  }
}
