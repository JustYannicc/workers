// @vitest-environment jsdom
import { afterEach, expect, it } from 'vitest'
import {
  MAX_OWN_CSS,
  OWN_CSS_KEY,
  ownCssOf,
  ownCssWith,
  readOwnCss,
  saveOwnCss,
  writeOwnCss,
} from './own-css'

afterEach(() => {
  writeOwnCss({ on: false, css: '', styles: {} })
  localStorage.clear()
})

it('a text for one style counts with that style alone, before the one for all', () => {
  saveOwnCss(null, 'every')
  saveOwnCss('ade:calm', 'calm')
  saveOwnCss('woods/green', 'woods')
  const prefs = readOwnCss()
  expect(ownCssWith(prefs, 'ade:calm')).toEqual(['calm', 'every'])
  expect(ownCssWith(prefs, 'woods/green')).toEqual(['woods', 'every'])
  expect(ownCssWith(prefs, 'ade:iii')).toEqual(['every'])
  expect(ownCssWith({ ...prefs, on: false }, 'ade:calm')).toEqual([])
})

it('an emptied text is gone, and what was typed before styles still counts', () => {
  localStorage.setItem(OWN_CSS_KEY, JSON.stringify({ on: true, css: 'old' }))
  expect(ownCssWith(readOwnCss(), 'ade:iii')).toEqual(['old'])
  saveOwnCss('ade:calm', 'calm')
  saveOwnCss('ade:calm', '')
  expect(readOwnCss()).toEqual({ on: true, css: 'old', styles: {} })
})

it('takes no key that is no style, and no text that is too long', () => {
  const styles = {
    'ade:calm': 'kept',
    'ade:long': 'x'.repeat(MAX_OWN_CSS + 1),
    'ade:number': 3,
    calm: 'no style',
    '../ade:calm': 'no style',
    constructor: 'no style',
  }
  localStorage.setItem(OWN_CSS_KEY, JSON.stringify({ on: true, styles }))
  expect(readOwnCss().styles).toEqual({ 'ade:calm': 'kept' })
  for (const bad of [null, 'text', 7, ['a']]) {
    localStorage.setItem(OWN_CSS_KEY, JSON.stringify({ on: true, styles: bad }))
    expect(readOwnCss().styles).toEqual({})
  }
})

it('with too many styles the one just written stays', () => {
  for (let at = 0; at < 60; at += 1) saveOwnCss(`ade:s${at}`, `${at}`)
  saveOwnCss('ade:s20', 'again')
  saveOwnCss('ade:new', 'new')
  const prefs = readOwnCss()
  expect(Object.keys(prefs.styles)).toHaveLength(50)
  expect(ownCssOf(prefs, 'ade:s20')).toBe('again')
  expect(ownCssOf(prefs, 'ade:new')).toBe('new')
  expect(ownCssOf(prefs, 'ade:s0')).toBe('')
})
