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
