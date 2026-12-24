import { renderToStaticMarkup } from 'react-dom/server'
import { beforeEach, expect, it, vi } from 'vitest'
import { ALL_HARNESS_CAPABILITIES } from '@/lib/harnesses'
import { ComposerModelPicker } from './ComposerModelPicker'

const drawn = vi.hoisted(() => vi.fn())
vi.mock('./ModelPicker', () => ({
  ModelPicker: (props: object) => {
    drawn(props)
    return null
  },
}))

beforeEach(() => drawn.mockClear())

it.each(['narrow', 'wide'] as const)(
  "stars models for the chat's own harness in the %s toolbar",
  (layout) => {
    renderToStaticMarkup(
      <ComposerModelPicker
        layout={layout}
        harness="claude-code"
        capabilities={ALL_HARNESS_CAPABILITIES}
        selected={null}
        options={[]}
        locked={false}
        onSelect={() => {}}
        thinkingLevel="default"
        onThinkingLevelChange={() => {}}
      />,
    )
    expect(drawn).toHaveBeenCalledExactlyOnceWith(
      expect.objectContaining({ harness: 'claude-code' }),
    )
  },
)
