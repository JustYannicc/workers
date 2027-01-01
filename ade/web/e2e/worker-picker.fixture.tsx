import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { useState } from 'react'
import { createRoot } from 'react-dom/client'
import {
  ModelPicker,
  type ModelPickerProps,
} from '../src/components/chat/ModelPicker'
import type { ProviderOptionDescriptor } from '../src/components/chat/model-picker/lib/types'
import { TooltipProvider } from '../src/components/shadcn/tooltip'
import { BUILT_IN_HARNESS, type HarnessEntry } from '../src/lib/harnesses'
import { pickerLooks, readPickerLook } from '../src/lib/model-picker-look'
import type { ModelOption, SpeedLevel, ThinkingLevel } from '../src/types/chat'
import type { ModelPickerLookProps } from '../src/types/injectable-ui'
import '../src/index.css'

/** What a look was handed last, for the tests to read. */
declare global {
  interface Window {
    handed?: ModelPickerLookProps
    /** Lets the look arrive that a test holds back. */
    arrive?: () => void
  }
}

const query = new URLSearchParams(window.location.search)

/** A made-up worker's look: two columns, and every piece in it. */
function Shelves(props: ModelPickerLookProps) {
  window.handed = props
  const { harnesses, rows, options, narrow } = props
  const { Search, Harness, Model, Star, Fold, Option, Logo } = props
  return (
    <div className={narrow ? 'p-3' : 'flex w-140 gap-4 p-3'} data-shelves>
      <div className="flex flex-1 flex-col gap-1">
        <Search className="h-9 border border-edge px-2" />
        <div className="flex flex-wrap gap-1">
          {harnesses.map(({ id, name, open }) => (
            <Harness key={id} id={id} className={open ? 'font-medium' : ''}>
              <Logo id={id} /> {name}
            </Harness>
          ))}
        </div>
        {rows.map((row) =>
          row.kind === 'fold' ? (
            <Fold key={row.id} id={row.id} />
          ) : (
            <div key={row.id} className="flex gap-2">
              <Model
                id={row.id}
                className={row.chosen ? 'flex-1 bg-surface-selected' : 'flex-1'}
              >
                {query.has('lies') ? 'Something else' : row.name}
              </Model>
              {row.starred === null ? null : (
                <Star id={row.id}>{row.starred ? '★' : '☆'}</Star>
              )}
            </div>
          ),
        )}
      </div>
      <div className="flex flex-col gap-1">
        {options.map((option) => (
          <div key={option.id}>
            {option.label}
            {option.values.map((value) => (
              <Option key={value.id} id={option.id} value={value.id}>
                {value.label}
              </Option>
            ))}
          </div>
        ))}
        {query.has('quiet') ? null : <props.Notices />}
        <props.Manage />
        <props.Close />
      </div>
      {query.has('covers') ? (
        <div className="fixed inset-0 z-50 bg-surface-selected" data-cover />
      ) : null}
    </div>
  )
}

const LOOKS: Record<string, () => Promise<{ default: typeof Shelves }>> = {
  throws: async () => ({
    default: () => {
      throw new Error('this look throws')
    },
  }),
  fails: () => Promise.reject(new Error('not there')),
  hangs: () => new Promise(() => {}),
  late: () =>
    new Promise((resolve) => {
      window.arrive = () => resolve({ default: Shelves })
    }),
}
if (!query.has('gone'))
  pickerLooks.offer(
    readPickerLook(
      {
        id: 'shelves',
        title: 'Shelves',
        load:
          LOOKS[query.get('load') ?? ''] ??
          (async () => ({ default: Shelves })),
      },
      'mywork',
      'mywork/page.js',
      () => 'one',
    ),
  )
// Another worker's look, that never comes.
pickerLooks.offer(
  readPickerLook(
    { id: 'slow', title: 'Slow', load: () => new Promise(() => {}) },
    'theirs',
    'theirs/page.js',
    () => 'one',
  ),
)
if (!query.has('elsewhere')) pickerLooks.choose('mywork/shelves')
else pickerLooks.receive('mywork/shelves')

const option = (
  id: string,
  label: string,
  ...values: string[]
): ProviderOptionDescriptor => ({
  id,
  label,
  type: 'select',
  options: values.map((value, index) => ({
    id: value,
    label: value,
    isDefault: index === 0,
  })),
})

const MORE = [
  option('contextWindow', 'Context window', '200k', '1M'),
  option('sandbox', 'Sandbox', 'read-only', 'full access'),
  option('network', 'Network', 'off', 'on'),
  option('fixed', 'Fixed', 'one value'),
  {
    id: 'thinking',
    label: 'Thinking',
    type: 'boolean',
    currentValue: true,
  } as ProviderOptionDescriptor,
]
// Acme takes a key and costs by use; Borealis has a plan.
const options: ModelOption[] = [
  ['acme', 'Acme', query.has('many') ? 6 : 2] as const,
  ['borealis', 'Borealis', 3] as const,
].flatMap(([maker, name, count]) =>
  Array.from({ length: count }, (_, index) => index + 1).map((n) => ({
    id: `${maker}::secret-id-${n}`,
    label: `${name} model ${n}`,
    supportsThinking: true,
    reasoningEfforts: ['low', 'medium', 'high'].map((effort) => ({ effort })),
    speeds: [{ speed: 'fast' }],
    optionDescriptors: undefined,
    ...(query.has('more')
      ? {
          optionDescriptors: [
            {
              ...option('effort', 'Reasoning', 'low', 'medium', 'high'),
              role: 'reasoning',
            } as ProviderOptionDescriptor,
            ...MORE,
          ],
        }
      : {}),
  })),
)
/** Its worker says more than a look may hear. */
const AWAY: HarnessEntry = {
  ...BUILT_IN_HARNESS,
  id: 'acp-away',
  name: 'Away',
  state: 'sign_in',
  detail: 'Sign in as jo@example.com at 10.0.0.7 first',
}
const providers = [
  {
    id: 'acme',
    display_name: 'Acme',
    supports_model_listing: true,
    credential_env_var: 'ACME_API_KEY',
    configured: true,
    available: true,
  },
  {
    id: 'borealis',
    display_name: 'Borealis',
    supports_model_listing: true,
    configured: true,
    available: true,
  },
]

function Page() {
  const [value, setValue] = useState('borealis::secret-id-1')
  const [effort, setEffort] = useState<ThinkingLevel>('medium')
  const [speed, setSpeed] = useState<SpeedLevel>('standard')
  const [chosen, setChosen] = useState<ModelPickerProps['modelOptions']>()
  const [sent, setSent] = useState('')
  return (
    <main className="flex h-dvh flex-col items-end justify-end gap-2 p-4">
      <ModelPicker
        value={value}
        options={query.has('reading') ? [] : options}
        // With a harness to choose it opens while its list is still read.
        loading={query.has('reading')}
        {...(query.has('reading') || query.has('away')
          ? {
              choice: {
                entries: query.has('away')
                  ? [BUILT_IN_HARNESS, AWAY]
                  : [BUILT_IN_HARNESS],
                reasonFor: () => null,
                note: null,
                onPick: () => ({ asks: false }),
                onOpen: () => {},
              },
            }
          : {})}
        providers={providers}
        thinkingLevel={effort}
        onChange={setValue}
        onThinkingLevelChange={setEffort}
        speed={speed}
        onSpeedChange={setSpeed}
        modelOptions={chosen}
        onModelOptionsChange={setChosen}
        lockedReason={query.has('locked') ? 'This chat keeps its model' : null}
        showRefresh={false}
        triggerAppearance="subtle"
      />
      <input
        aria-label="Message"
        className="h-9 w-80 border border-edge px-2"
        onKeyDown={(event) => {
          if (event.key === 'Enter') setSent(event.currentTarget.value)
        }}
      />
      <output data-sent>{sent}</output>
    </main>
  )
}

const root = document.getElementById('root')
if (root)
  createRoot(root).render(
    <QueryClientProvider client={new QueryClient()}>
      <TooltipProvider>
        <Page />
      </TooltipProvider>
    </QueryClientProvider>,
  )
