import { describe, expect, it } from 'vitest'
import { contentOf, fieldHint, formsOf, missingFields, soleChoice, waitingText } from '../src/forms'
import { statusBarText } from '../src/presentation'
import type { FormField, OpenForm } from '../src/types'
import { list, NOW, server } from './fixtures/servers'

const field = (over: Partial<FormField> = {}): FormField => ({
  name: 'approval_choice',
  label: 'Allow this?',
  description: null,
  required: true,
  kind: 'choice',
  options: [
    { value: 'ALLOW_ONCE', label: 'Allow once' },
    { value: 'DENY_ONCE', label: "Don't allow" },
  ],
  format: null,
  min: null,
  max: null,
  ...over,
})
const form = (fields: FormField[], over: Partial<OpenForm> = {}): OpenForm => ({
  id: 'f1',
  server: 'linear',
  tool: 'send',
  asked_at: NOW,
  expires_at: NOW + 1000,
  parts: [{ key: 'p', message: 'm', fields }],
  ...over,
})
const other = (kind: FormField['kind'], over: Partial<FormField> = {}) =>
  field({ name: kind, label: kind, kind, options: [], required: false, ...over })

describe('forms', () => {
  it('answers by button only a form that is one choice', () => {
    expect(soleChoice(form([field()]))?.field.name).toBe('approval_choice')
    expect(soleChoice(form([field(), other('string')]))).toBeNull()
    expect(soleChoice(form([other('boolean')]))).toBeNull()
    expect(soleChoice(form([]))).toBeNull()
    const part = { key: 'q', message: '', fields: [field()] }
    expect(soleChoice(form([], { parts: [part, { ...part, key: 'r' }] }))).toBeNull()
    const many = Array.from({ length: 7 }, (_, i) => ({ value: `${i}`, label: `${i}` }))
    expect(soleChoice(form([field({ options: many })]))).toBeNull()
  })

  it('sends typed values, leaves blanks out and fills nothing in', () => {
    const f = form([other('string'), other('number'), other('integer'), other('boolean'), other('choices')])
    expect(contentOf(f, {})).toEqual({ p: {} })
    const typed = { p: { string: 'a', number: '1.5', integer: '2', boolean: 'false', choices: ['x'] } }
    expect(contentOf(f, typed)).toEqual({ p: { string: 'a', number: 1.5, integer: 2, boolean: false, choices: ['x'] } })
    expect(contentOf(f, { p: { string: '', number: 'abc', choices: [] } })).toEqual({ p: { number: 'abc' } })
  })

  it('names the required fields still blank', () => {
    const f = form([field(), other('string')])
    expect(missingFields(f, {})).toEqual(['Allow this?'])
    expect(missingFields(f, { p: { approval_choice: 'ALLOW_ONCE' } })).toEqual([])
  })

  it('says what a field takes and how many forms wait', () => {
    expect(fieldHint(other('string', { min: 2, max: 3 }))).toBe('2 to 3 characters')
    expect(fieldHint(other('string', { format: 'email' }))).toBe('email')
    expect(fieldHint(other('integer', { min: 0 }))).toBe('At least 0')
    expect(fieldHint(other('choices', { max: 2 }))).toBe('At most 2 choices')
    expect(waitingText(1)).toBe('1 form waiting')
    expect(formsOf([form([]), form([], { server: 'docs' })], 'docs')).toHaveLength(1)
    expect(statusBarText(list([server()]), 2)).toMatch(/ · 2 forms waiting$/)
    expect(statusBarText(list([server()]))).not.toContain('waiting')
  })
})
