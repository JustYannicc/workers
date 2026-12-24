import type { FormField, FormPart, OpenForm } from './types'

/** What a person typed or picked, by part and field; nothing is filled in for them. */
export type FormDraft = Record<string, Record<string, string | string[]>>
export type FormContent = Record<string, Record<string, unknown>>

const MOST_BUTTONS = 6

/** The one choice a form is, when it asks nothing else: its options are then the buttons that answer it. */
export function soleChoice(form: OpenForm): { part: FormPart; field: FormField } | null {
  const [part, ...others] = form.parts
  if (!part || others.length > 0 || part.fields.length !== 1) return null
  const [field] = part.fields
  return field.kind === 'choice' && field.options.length <= MOST_BUTTONS ? { part, field } : null
}

function typedValue(field: FormField, raw: string | string[] | undefined): unknown {
  if (Array.isArray(raw)) return raw.length > 0 || field.required ? raw : undefined
  if (raw === undefined || raw === '') return undefined
  if (field.kind === 'boolean') return raw === 'true'
  if (field.kind === 'number' || field.kind === 'integer') {
    // Text that is no number goes as typed: the worker says what the field takes.
    const n = Number(raw)
    return Number.isFinite(n) && raw.trim() !== '' ? n : raw
  }
  return raw
}

/** The answer's `content`: a field left blank is left out. */
export function contentOf(form: OpenForm, draft: FormDraft): FormContent {
  const out: FormContent = {}
  for (const part of form.parts) {
    const values = part.fields.map((field) => [field.name, typedValue(field, draft[part.key]?.[field.name])] as const)
    out[part.key] = Object.fromEntries(values.filter(([, value]) => value !== undefined))
  }
  return out
}

/** The labels of the required fields still blank. */
export function missingFields(form: OpenForm, draft: FormDraft): string[] {
  const content = contentOf(form, draft)
  return form.parts.flatMap((part) =>
    part.fields.filter((f) => f.required && content[part.key][f.name] === undefined).map((f) => f.label),
  )
}

/** What a field takes, when the server said. */
export function fieldHint(field: FormField): string {
  const { min, max } = field
  const unit = field.kind === 'string' ? ' characters' : field.kind === 'choices' ? ' choices' : ''
  const bounds =
    min !== null && max !== null
      ? `${min} to ${max}${unit}`
      : min !== null
        ? `At least ${min}${unit}`
        : max !== null
          ? `At most ${max}${unit}`
          : ''
  return [field.format, bounds].filter(Boolean).join(' · ')
}

export const formsOf = (forms: OpenForm[], server: string): OpenForm[] => forms.filter((f) => f.server === server)

export const waitingText = (n: number): string => `${n} ${n === 1 ? 'form' : 'forms'} waiting`
