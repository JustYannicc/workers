// Copyright (c) 2026 T3 Tools Inc. (MIT, see ade/NOTICE)
// The size, the shortcut and the file names are from
// packages/client-runtime/src/textPaste.ts.

import { uid } from '@/hooks/use-conversations'
import type { Attachment } from '@/types/chat'
import { bytesToBase64 } from './shared'

const LONG_PASTE_BYTES = 32 * 1024
/** Above this a chip goes without its preview, like a picked file. */
const MAX_PREVIEW_BYTES = 1_000_000

export const LONG_PASTE_NOTICE =
  'The pasted text was long, so it is attached as a file. Paste with Shift too (⌘⇧V or Ctrl+Shift+V) to keep it in the message.'

/** Non-Latin layouts report the typed letter; the physical key counts then. */
function isVKey(event: Pick<KeyboardEvent, 'key' | 'code'>): boolean {
  const key = event.key.toLowerCase()
  return /^[a-z]$/.test(key) ? key === 'v' : event.code === 'KeyV'
}

/** ⌘⇧V, or Ctrl+Shift+V: the paste that stays text. */
export function isPasteAsText(
  event: Pick<
    KeyboardEvent,
    'key' | 'code' | 'metaKey' | 'ctrlKey' | 'altKey' | 'shiftKey'
  >,
): boolean {
  return (
    isVKey(event) &&
    event.shiftKey &&
    !event.altKey &&
    event.metaKey !== event.ctrlKey
  )
}

function nextName(existing: readonly string[]): string {
  const names = new Set(existing.map((name) => name.toLowerCase()))
  if (!names.has('pasted-text.txt')) return 'pasted-text.txt'
  for (let sequence = 2; ; sequence += 1) {
    const candidate = `pasted-text-${sequence}.txt`
    if (!names.has(candidate)) return candidate
  }
}

/**
 * The file a pasted text becomes when it is too long for the box, else null.
 * The size is counted in bytes: characters understate many scripts.
 */
export function longPaste(
  text: string,
  present: readonly Pick<Attachment, 'name'>[],
): Attachment | null {
  // A character is at most three bytes here, so most pastes end at this line.
  if (text.length * 3 < LONG_PASTE_BYTES) return null
  const bytes = new TextEncoder().encode(text)
  if (bytes.length < LONG_PASTE_BYTES) return null
  const name = nextName(present.map((file) => file.name))
  const type = 'text/plain'
  return {
    id: uid(),
    name,
    size: bytes.length,
    type,
    file: new File([bytes], name, { type }),
    ...(bytes.length <= MAX_PREVIEW_BYTES
      ? { dataUrl: `data:${type};base64,${bytesToBase64(bytes)}` }
      : {}),
  }
}
