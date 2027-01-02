// jsdom has no layout. A sheet still needs observers and the Web Animations
// lifecycle to finish attaching and release its dialog layer on close.
// Only sheet suites opt in so observer-free fallbacks stay testable.
class LayoutObserver {
  observe() {}
  unobserve() {}
  disconnect() {}
  takeRecords() {
    return []
  }
}

if (!globalThis.ResizeObserver) {
  globalThis.ResizeObserver = LayoutObserver
}
if (!globalThis.IntersectionObserver) {
  class VisibilityObserver extends LayoutObserver {
    root = null
    rootMargin = '0px'
    scrollMargin = '0px'
    thresholds = [0]
  }
  globalThis.IntersectionObserver = VisibilityObserver
}

if (!Element.prototype.animate) {
  Element.prototype.animate = () => {
    let cancelled = false
    const animation = {
      cancel() {
        cancelled = true
      },
      pause() {},
      play() {},
    } as Animation
    queueMicrotask(() => {
      if (!cancelled)
        animation.onfinish?.call(
          animation,
          new Event('finish') as AnimationPlaybackEvent,
        )
    })
    return animation
  }
}
