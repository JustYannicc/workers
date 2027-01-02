import {
  CollapsiblePanel,
  Collapsible as Root,
  CollapsibleTrigger as Trigger,
} from '@ui-sdk/react/collapsible'
import { renderElement } from '@ui-sdk/react/primitive'
import { controlRender } from '@/lib/control'
import type { StyledPart } from '@/lib/popup'

function Collapsible({
  render,
  'data-slot': slot = 'collapsible',
  'data-disabled': disabledMarker,
  ...props
}: StyledPart<typeof Root> & {
  'data-slot'?: string
  'data-disabled'?: boolean | string
}) {
  return (
    <Root
      {...props}
      render={(attrs, state) =>
        renderElement(
          'div',
          {
            ...attrs,
            'data-slot': slot,
            'data-disabled': disabledMarker ?? attrs['data-disabled'],
          },
          render,
          state,
        )
      }
    />
  )
}

function CollapsibleTrigger({
  render,
  nativeButton: _nativeButton,
  ...props
}: StyledPart<typeof Trigger> & { nativeButton?: boolean }) {
  return (
    <Trigger
      {...props}
      render={(attrs, state) =>
        renderElement(
          'button',
          {
            ...attrs,
            disabled: props.disabled || state.disabled,
            'data-panel-open': state.open ? '' : undefined,
            'aria-controls': props['aria-controls'] ?? attrs['aria-controls'],
          },
          render,
          state,
        )
      }
    />
  )
}

function CollapsibleContent({
  render,
  ...props
}: StyledPart<typeof CollapsiblePanel>) {
  return (
    <CollapsiblePanel
      render={controlRender('div', 'collapsible-content', render)}
      {...props}
    />
  )
}

export { Collapsible, CollapsibleContent, CollapsibleTrigger }
