import { copyText } from '@iii-dev/console-ui/format'
import { stackedToast, toastManager } from '@/components/ui/Toast'
import { announce } from '@/lib/announce'

/**
 * Clipboard writes that survive insecure origins (`http://<LAN-IP>`, where
 * `navigator.clipboard` is undefined). The implementation is the shared
 * `@iii-dev/console-ui/format` one so workers and the Console copy alike.
 */

/** One message for all failed copies: a second one doesn't stack on it. */
const COPY_FAILED = 'copy-failed'
const FAILED = "Couldn't copy"

interface CopyPlace {
  /** The button itself shows a failure: no message in the corner. */
  showsFailure?: boolean
  /** The place has a line for screen readers: nothing is said for it. */
  speaks?: boolean
}

/**
 * Copy, and say how it went (`sayCopied`). The result is whether it worked;
 * it never throws.
 */
export async function copyTextToClipboard(
  text: string,
  place?: CopyPlace,
): Promise<boolean> {
  const ok = await copyText(text)
  sayCopied(ok, place)
  return ok
}

/**
 * A copy that failed says so in the corner, or the person pastes what they had
 * copied before. A screen reader hears one that worked.
 */
export function sayCopied(
  ok: boolean,
  { showsFailure = false, speaks = false }: CopyPlace = {},
): void {
  if (ok) toastManager.close(COPY_FAILED)
  if (ok || showsFailure) {
    if (!speaks) announce(ok ? 'Copied' : FAILED)
    return
  }
  toastManager.add({
    ...stackedToast({
      type: 'error',
      title: FAILED,
      description:
        'The browser did not allow it. The clipboard still has what was in it before.',
      priority: 'high',
      data: { hideCopyButton: true },
    }),
    id: COPY_FAILED,
  })
}

/**
 * Copies a text that is still being fetched. A browser lets a page write to the
 * clipboard only right after a click, and Safari forgets the click while the
 * page waits: it takes the promise instead. False: nothing was copied. Rejects
 * when the text can't be had.
 */
export async function copyTextWhenReady(
  text: Promise<string>,
): Promise<boolean> {
  if (typeof ClipboardItem === 'undefined' || !navigator.clipboard?.write) {
    return copyText(await text)
  }
  const blob = text.then((value) => new Blob([value], { type: 'text/plain' }))
  // The browser may refuse before the text fails: then nobody else listens.
  blob.catch(() => {})
  try {
    await navigator.clipboard.write([new ClipboardItem({ 'text/plain': blob })])
    return true
  } catch {
    // A browser that wants the text itself, or the text that failed.
    return copyText(await text)
  }
}

/**
 * Copy the same thing as HTML and as plain text; the place it is pasted into
 * takes what it knows. Says how it went, as `copyTextToClipboard` does. False
 * when the HTML could not go along.
 */
export async function copyHtmlToClipboard(
  html: string,
  text: string,
  place?: CopyPlace,
): Promise<boolean> {
  const ok = await copyHtml(html, text)
  sayCopied(ok, place)
  return ok
}

async function copyHtml(html: string, text: string): Promise<boolean> {
  const flavors = {
    // Without it Windows apps read the bytes in their own encoding.
    'text/html': `<meta charset="utf-8">${html}`,
    'text/plain': text,
  }
  if (typeof ClipboardItem !== 'undefined' && navigator.clipboard?.write) {
    try {
      const blobs = Object.entries(flavors).map(([type, data]) => [
        type,
        new Blob([data], { type }),
      ])
      await navigator.clipboard.write([
        new ClipboardItem(Object.fromEntries(blobs)),
      ])
      return true
    } catch {
      // Permissions can reject even on secure origins: try the fallback.
    }
  }
  return copyWithEvent(flavors)
}

/**
 * The way without `navigator.clipboard`: the browser's own copy, answered with
 * our flavors. It copies only while something is selected, so a hidden word
 * is; focus stays where it is, or an open menu would close.
 */
function copyWithEvent(flavors: Record<string, string>): boolean {
  const selection = document.getSelection()
  if (!selection) return false
  const ranges = Array.from({ length: selection.rangeCount }, (_, index) =>
    selection.getRangeAt(index),
  )
  const word = document.createElement('span')
  word.textContent = 'copy'
  word.setAttribute('aria-hidden', 'true')
  word.style.cssText =
    'position:fixed;top:0;opacity:0;-webkit-user-select:text;user-select:text'
  let copied = false
  const answer = (event: ClipboardEvent) => {
    if (!event.clipboardData) return
    for (const [type, data] of Object.entries(flavors)) {
      event.clipboardData.setData(type, data)
    }
    event.preventDefault()
    event.stopPropagation()
    copied = true
  }
  document.body.append(word)
  document.addEventListener('copy', answer, true)
  try {
    selection.selectAllChildren(word)
    return document.execCommand('copy') && copied
  } catch {
    return false
  } finally {
    document.removeEventListener('copy', answer, true)
    word.remove()
    selection.removeAllRanges()
    for (const range of ranges) selection.addRange(range)
  }
}
