// The worker's settings, drawn from the JSON Schema it registers (schemars, draft-07), so every
// setting stays editable beside the route cards: a text, number, switch or choice per scalar, a
// comma list for a list of words, a section per object, and JSON for the rest (lists of
// objects, maps, a nullable object such as the node guard).
import {
  Button,
  CodeEditor,
  Input,
  type JsonValue,
  Select,
  SettingsField,
  SettingsList,
  SettingsSection,
  Switch,
} from '@iii-dev/console-ui'
import { useState } from 'react'

import { choicesOf, read, resolve, type Schema, withPath } from './schema'
import { parseField } from './validation'

type Kind = 'object' | 'string' | 'number' | 'boolean' | 'choice' | 'words' | 'json'

function kindOf(schema: Schema, nullable: boolean): Kind {
  if (Array.isArray(schema.enum) && schema.enum.every((v) => typeof v === 'string')) return 'choice'
  const any = (schema.anyOf ?? schema.oneOf) as Schema[] | undefined
  if (Array.isArray(any) && any.every((s) => Array.isArray(s.enum) || typeof s.const === 'string')) return 'choice'
  switch (schema.type) {
    case 'object':
      return schema.properties && !nullable ? 'object' : 'json'
    case 'string':
      return 'string'
    case 'integer':
    case 'number':
      return 'number'
    case 'boolean':
      return 'boolean'
    case 'array': {
      const items = schema.items as Schema | undefined
      return items?.type === 'string' ? 'words' : 'json'
    }
    default:
      return 'json'
  }
}

function labelOf(key: string): string {
  const words = key.replace(/_/g, ' ')
  return words.charAt(0).toUpperCase() + words.slice(1)
}

function display(value: JsonValue | undefined, kind: Kind) {
  if (value === undefined) return ''
  if (kind === 'json') return JSON.stringify(value, null, 2)
  if (Array.isArray(value)) return value.join(', ')
  return String(value)
}

export type FieldsProps = {
  root: Schema
  schema: Schema
  /** The whole configuration value. */
  value: JsonValue
  path: readonly string[]
  onChange: (next: JsonValue) => void
  errors?: ReadonlyMap<string, string>
  /** Dotted paths drawn elsewhere (the routes). */
  omit?: readonly string[]
}

/** One settings row per scalar property of `schema` at `path`, and a section per object. */
export function SchemaFields({ root, schema, value, path, onChange, errors, omit = [] }: FieldsProps) {
  // Preserve typing until a reset or the picker changes the underlying setting.
  const [edits, setEdits] = useState<Record<string, { text: string; expected: string }>>({})
  const properties = (schema.properties ?? {}) as Record<string, Schema>
  const entries = Object.entries(properties).filter(([key]) => !omit.includes([...path, key].join('.')))
  const resolved = entries.map(([key, raw]) => {
    const { schema: field, nullable } = resolve(raw, root)
    return { key, field, kind: kindOf(field, nullable) }
  })
  const rows = resolved.filter((r) => r.kind !== 'object')
  const sections = resolved.filter((r) => r.kind === 'object')

  return (
    <>
      {rows.length > 0 ? (
        <SettingsList>
          {rows.map(({ key, field, kind }) => {
            const fieldPath = [...path, key]
            const dotted = fieldPath.join('.')
            const id = `tailscale-setting-${fieldPath.join('-')}`
            const current = read(value, fieldPath)
            const shown = display(current, kind)
            const edit = edits[key]
            const text = edit?.expected === shown ? edit.text : shown
            const parse = (raw: string) => parseField(raw, kind, field, root, fieldPath, value)
            const parsed = text !== shown ? parse(text) : undefined
            const error = parsed?.error ?? errors?.get('/' + fieldPath.join('/'))
            const set = (next: JsonValue | undefined) => onChange(withPath(value, fieldPath, next))
            const change = (raw: string) => {
              const result = parse(raw)
              const send = kind !== 'json' && !result.error
              const expected = send ? display(result.value, kind) : shown
              setEdits((previous) => ({ ...previous, [key]: { text: raw, expected } }))
              if (send) set(result.value)
            }
            return (
              <SettingsField
                key={key}
                id={id}
                field={dotted}
                label={labelOf(key)}
                description={typeof field.description === 'string' ? field.description : undefined}
                error={error}
                controlSize={kind === 'json' ? 'full' : 'default'}
                renderControl={(control) => {
                  switch (kind) {
                    case 'boolean':
                      return (
                        <Switch
                          {...control}
                          checked={current === true}
                          onChange={(event) => set(event.currentTarget.checked)}
                        />
                      )
                    case 'choice':
                      return (
                        <Select
                          {...control}
                          value={typeof current === 'string' ? current : undefined}
                          options={choicesOf(field).map((choice) => ({ value: choice, label: choice }))}
                          onChange={set}
                        />
                      )
                    case 'json':
                      return (
                        <>
                          <CodeEditor id={control.id} aria-label={labelOf(key)} language="json" value={text} onChange={change} />
                          <Button
                            variant="secondary"
                            size="sm"
                            disabled={!parsed || !!parsed.error}
                            onClick={() => {
                              if (!parsed || parsed.error) return
                              set(parsed.value)
                              setEdits((previous) => ({ ...previous, [key]: { text: shown, expected: shown } }))
                            }}
                          >
                            Apply {labelOf(key)}
                          </Button>
                        </>
                      )
                    default:
                      return <Input {...control} inputMode={kind === 'number' ? 'numeric' : undefined} value={text} onChange={change} />
                  }
                }}
              />
            )
          })}
        </SettingsList>
      ) : null}
      {sections.map(({ key, field }) => (
        <SettingsSection
          key={key}
          data-field={[...path, key].join('.')}
          title={labelOf(key)}
          description={typeof field.description === 'string' ? field.description : undefined}
        >
          <SchemaFields
            root={root}
            schema={field}
            value={value}
            path={[...path, key]}
            onChange={onChange}
            errors={errors}
            omit={omit}
          />
        </SettingsSection>
      ))}
    </>
  )
}
