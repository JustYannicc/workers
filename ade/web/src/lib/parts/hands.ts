/**
 * Where the person put the focus themselves: with a press, with Tab or with an
 * arrow key. A script can focus a piece too, and then a key that was meant for
 * something else would land on it; such a key doesn't count.
 */
export interface Hands {
  /** The person, or the console for them, put the focus on it. */
  hold(element: Element): boolean
  /** The console moves the focus for the person. */
  give(element: HTMLElement): void
  /** Looks at everything below `root` until it is told to stop. */
  watch(root: HTMLElement): () => void
}

/** Moves the focus wherever it goes, not to one place. */
const ANYWHERE = 'anywhere'

export function createHands(): Hands {
  let held: Element | null = null
  /** Where a key or a press of this very moment may put the focus. */
  let going: Element | typeof ANYWHERE | null = null

  const now = (to: Element | typeof ANYWHERE) => {
    going = to
    // The browser moves the focus before the next task runs.
    setTimeout(() => {
      if (going === to) going = null
    })
  }
  return {
    hold: (element) => held === element,
    give(element) {
      element.focus({ preventScroll: true })
      // Also where the focus was already there.
      if (element.ownerDocument.activeElement === element) held = element
      element.scrollIntoView?.({ block: 'nearest' })
    },
    watch(root) {
      const { ownerDocument: page } = root
      const onKey = (event: KeyboardEvent) => {
        if (event.isTrusted && event.key === 'Tab') now(ANYWHERE)
      }
      const onPress = (event: MouseEvent) => {
        if (event.isTrusted && event.target instanceof Element)
          now(event.target)
      }
      const onFocus = ({ target }: FocusEvent) => {
        if (!(target instanceof Element) || target === held) return
        const byHand =
          going === ANYWHERE || (going !== null && target.contains(going))
        held = byHand ? target : null
      }
      const onBlur = () => {
        // The whole window lost it, and gives it back to the same piece.
        if (page.hasFocus()) held = null
      }
      page.addEventListener('keydown', onKey, true)
      page.addEventListener('mousedown', onPress, true)
      root.addEventListener('focusin', onFocus)
      root.addEventListener('focusout', onBlur)
      return () => {
        page.removeEventListener('keydown', onKey, true)
        page.removeEventListener('mousedown', onPress, true)
        root.removeEventListener('focusin', onFocus)
        root.removeEventListener('focusout', onBlur)
        held = null
      }
    },
  }
}
