import type { JsonValue } from '@iii-dev/console-ui'

export type Schema = Record<string, unknown>
export type Draft = Record<string, JsonValue>

export function draftOf(value: JsonValue | undefined): Draft {
  return value && typeof value === 'object' && !Array.isArray(value) ? (value as Draft) : {}
}

/** The value at `path`. */
export function read(value: JsonValue | undefined, path: readonly string[]): JsonValue | undefined {
  return path.reduce<JsonValue | undefined>((node, key) => draftOf(node)[key], value)
}

/** `value` with `next` at `path`; `undefined` takes the key out, so its default applies. */
export function withPath(value: JsonValue | undefined, path: readonly string[], next: JsonValue | undefined): Draft {
  const [key, ...rest] = path
  const copy = { ...draftOf(value) }
  const leaf = rest.length > 0 ? withPath(copy[key], rest, next) : next
  if (leaf === undefined) delete copy[key]
  else copy[key] = leaf
  return copy
}

/** `schema` with `$ref`, a single `allOf` and a nullable `anyOf` followed to what it is. */
export function resolve(schema: unknown, root: Schema): { schema: Schema; nullable: boolean } {
  let current = (schema && typeof schema === 'object' ? schema : {}) as Schema
  let nullable = false
  for (let hops = 0; hops < 8; hops += 1) {
    const ref = current.$ref
    if (typeof ref === 'string' && ref.startsWith('#/definitions/')) {
      const definitions = (root.definitions ?? {}) as Record<string, Schema>
      current = { ...definitions[ref.slice('#/definitions/'.length)], description: current.description }
      continue
    }
    const all = current.allOf
    if (Array.isArray(all) && all.length === 1) {
      current = { ...(all[0] as Schema), description: current.description ?? (all[0] as Schema).description }
      continue
    }
    const any = (current.anyOf ?? current.oneOf) as Schema[] | undefined
    if (Array.isArray(any)) {
      const others = any.filter((s) => s.type !== 'null')
      if (others.length === 1 && others.length < any.length) {
        nullable = true
        current = { ...others[0], description: current.description ?? others[0].description }
        continue
      }
    }
    break
  }
  const type = current.type
  if (Array.isArray(type) && type.includes('null')) {
    nullable = true
    const rest = type.filter((t) => t !== 'null')
    current = { ...current, type: rest.length === 1 ? rest[0] : rest }
  }
  return { schema: current, nullable }
}

export function choicesOf(schema: Schema): string[] {
  if (Array.isArray(schema.enum)) return schema.enum as string[]
  const any = (schema.anyOf ?? schema.oneOf) as Schema[]
  return any.flatMap((s) => (Array.isArray(s.enum) ? (s.enum as string[]) : [s.const as string]))
}
