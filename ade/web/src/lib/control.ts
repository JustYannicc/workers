import { type RenderProp, renderElement } from '@ui-sdk/react/primitive'

// Worker styles and composed controls use the public slot and axis attributes.
// Apply them after the primitive has assigned its own slot.
export function controlRender<State>(
  tag: string,
  slot: string,
  render?: RenderProp<State>,
): RenderProp<State> {
  return (props, state) =>
    renderElement(
      tag,
      {
        ...props,
        'data-slot': slot,
        ...axisAttributes(props['data-orientation']),
      },
      render,
      state,
    )
}

export function axisAttributes(orientation?: 'horizontal' | 'vertical') {
  return orientation ? { [`data-${orientation}`]: '' } : {}
}

// UI SDK keys choices by string. Keep identity for objects and distinguish 1 from "1".
export function choiceKeys() {
  const keys = new Map<unknown, string>()
  const values = new Map<string, unknown>()
  return {
    encode(value: unknown) {
      if (typeof value === 'string' && value && !value.startsWith('v:'))
        return value
      const existing = keys.get(value)
      if (existing) return existing
      const key = `v:${keys.size}`
      keys.set(value, key)
      values.set(key, value)
      return key
    },
    optional(value: unknown) {
      return value == null ? value : this.encode(value)
    },
    decode(key: string) {
      return values.has(key) ? values.get(key) : key
    },
  }
}
