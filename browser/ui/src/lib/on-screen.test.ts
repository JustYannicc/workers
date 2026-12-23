import { describe, expect, it } from 'vitest'
import { watchInView } from './on-screen'

describe('watchInView', () => {
  it('follows a column that is swiped off the screen and back, until it ends', () => {
    let tell: (entries: { isIntersecting: boolean }[]) => void = () => {}
    let watched: Element | null = null
    class Fake {
      constructor(callback: typeof tell) {
        tell = callback
      }
      observe(el: Element) {
        watched = el
      }
      disconnect() {
        watched = null
      }
    }
    const el = {} as Element
    const seen: boolean[] = []
    const end = watchInView(el, (inView) => seen.push(inView), Fake)
    expect(watched).toBe(el)
    tell([{ isIntersecting: true }])
    tell([{ isIntersecting: true }, { isIntersecting: false }])
    tell([{ isIntersecting: true }])
    expect(seen).toEqual([true, false, true])
    end()
    expect(watched).toBeNull()
  })

  it('counts as in view where nothing can tell', () => {
    const seen: boolean[] = []
    watchInView({} as Element, (inView) => seen.push(inView), undefined)
    expect(seen).toEqual([true])
  })
})
