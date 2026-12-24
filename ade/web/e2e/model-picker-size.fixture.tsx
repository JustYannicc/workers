import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { useEffect, useState } from 'react'
import { createRoot } from 'react-dom/client'
import { ChatSettingsSheet } from '../src/components/chat/ChatSettingsSheet'
import { ModelPicker } from '../src/components/chat/ModelPicker'
import type { HarnessChoice } from '../src/components/chat/model-picker/types'
import { TooltipProvider } from '../src/components/shadcn/tooltip'
import { BUILT_IN_HARNESS } from '../src/lib/harnesses'
import { __setIiiClientDepsForTests } from '../src/lib/iii-client'
import {
  catalogRowsToModelOptions,
  fetchHarnessModels,
} from '../src/lib/models-catalog'
import type { ModelOption, SpeedLevel, ThinkingLevel } from '../src/types/chat'
import '../src/index.css'

const EFFORTS = ['low', 'medium', 'high', 'xhigh'].map((effort) => ({ effort }))

const PROVIDERS = [
  ['acme', 'Acme', 14],
  ['borealis', 'Borealis', 9],
  ['cobalt', 'Cobalt', 3],
] as const

const allOptions: ModelOption[] = PROVIDERS.flatMap(([id, name, count]) =>
  Array.from({ length: count }, (_, index) => ({
    id: `${id}::model-${index + 1}`,
    label: `${name} model ${index + 1}`,
    // Every third model has a fixed effort, so the effort row changes too.
    ...(index % 3 === 2
      ? { supportsThinking: false }
      : { supportsThinking: true, reasoningEfforts: EFFORTS }),
    speeds: [{ speed: 'fast' }],
  })),
)

const providers = [
  ...PROVIDERS.map(([id, name]) => ({
    id,
    display_name: name,
    supports_model_listing: true,
    credential_env_var: `${id.toUpperCase()}_API_KEY`,
    configured: true,
    available: true,
  })),
  {
    id: 'dune',
    display_name: 'Dune',
    supports_model_listing: true,
    credential_env_var: 'DUNE_API_KEY',
    configured: false,
    available: true,
  },
]

/** Two more harnesses: one with models of its own, one that is signed out. */
const harnesses = [
  BUILT_IN_HARNESS,
  { ...BUILT_IN_HARNESS, id: 'acp-codex', name: 'Codex' },
  {
    ...BUILT_IN_HARNESS,
    id: 'acp-grok',
    name: 'Grok',
    state: 'sign_in' as const,
    detail: 'Sign in to Grok first',
  },
]

/** No engine: only that harness's list of models is answered. */
const engine = {
  call: async ({
    function_id,
    payload,
  }: {
    function_id: string
    payload?: { harness?: string }
  }) => {
    if (
      function_id !== 'harness::harnesses::models' ||
      payload?.harness !== 'acp-codex'
    )
      throw new Error(`${function_id}: no engine`)
    return {
      providers: [{ id: 'nova', display_name: 'Nova', available: true }],
      models: Array.from({ length: 6 }, (_, index) => ({
        id: `model-${index + 1}`,
        provider: 'nova',
        display_name: `Nova model ${index + 1}`,
        supports_thinking: true,
        supports_thinking_off: false,
        reasoning_efforts: EFFORTS,
        legacy: index > 3,
      })),
    }
  },
}
__setIiiClientDepsForTests({
  resolveNamespace: async () => undefined,
  savedEngine: () => undefined,
  registerWorker: () =>
    new Proxy(engine, {
      get: (target, name) =>
        name === 'call' ? target.call : () => ({ unregister: () => {} }),
    }) as never,
})

/**
 * `?stars=2,3,4` stars those Acme models (saved the way they were before a
 * favorite had a harness), `?stars=none` none; `?models=4` offers only that
 * many, a list with nothing to scroll.
 */
const query = new URLSearchParams(window.location.search)
const stars = query.get('stars') ?? '1,2,3,4,5'
if (stars !== 'none') {
  localStorage.setItem(
    'iii-chat-pinned-models',
    JSON.stringify(
      stars
        .split(',')
        .map((n) => ({ id: `acme::model-${n}`, effort: 'default' })),
    ),
  )
}
const options = allOptions.slice(0, Number(query.get('models') ?? 99))

function Fixture() {
  const [value, setValue] = useState('acme::model-1')
  const [effort, setEffort] = useState<ThinkingLevel>('medium')
  const [speed, setSpeed] = useState<SpeedLevel>('standard')
  const [harness, setHarness] = useState(BUILT_IN_HARNESS.id)
  const choice: HarnessChoice = {
    entries: harnesses,
    reasonFor: ({ state, detail }) =>
      state === 'ready' ? null : (detail ?? 'Not ready'),
    noteFor: () => null,
    onPick: (entry, model, level) => {
      setHarness(entry.id)
      setValue(model ?? '')
      setEffort(level)
      return { asks: false }
    },
    onOpen: () => {},
  }
  // Like the chat: another harness's models are not there at once.
  const own = harness === BUILT_IN_HARNESS.id
  const [others, setOthers] = useState<ModelOption[]>([])
  useEffect(() => {
    if (own) return
    const read = async () => {
      await new Promise((done) => setTimeout(done, 300))
      const { rows } = await fetchHarnessModels(harness)
      setOthers(catalogRowsToModelOptions(rows))
    }
    void read()
  }, [own, harness])
  const offered = own ? options : others
  const loading = offered.length === 0
  // `?at=top` puts the trigger near the top, where the picker opens below it;
  // `?at=left` holds its left edge, so a longer label moves its right one;
  // `?at=wide` lets it fill the row, as a form field does.
  const at = query.get('at')
  if (at === 'sheet') {
    return (
      <ChatSettingsSheet
        open
        onOpenChange={() => {}}
        model={value}
        modelOptions={offered}
        catalogLoading={loading}
        harness={harness}
        harnessChoice={choice}
        permissionMode="manual"
        thinkingLevel={effort}
        onModelChange={setValue}
        onThinkingLevelChange={setEffort}
        onPermissionModeChange={() => {}}
      />
    )
  }
  return (
    <main
      className={`flex h-dvh p-4 ${at === 'top' ? 'items-start' : 'items-end'} ${at === 'left' ? 'pl-120' : 'justify-end'}`}
    >
      <ModelPicker
        value={value}
        options={offered}
        loading={loading}
        harness={harness}
        choice={choice}
        providers={providers}
        thinkingLevel={effort}
        onChange={setValue}
        onThinkingLevelChange={setEffort}
        speed={speed}
        onSpeedChange={setSpeed}
        showRefresh={false}
        triggerAppearance={at === 'wide' ? 'default' : 'subtle'}
        className={at === 'wide' ? 'w-full' : undefined}
      />
    </main>
  )
}

createRoot(document.getElementById('root') as HTMLElement).render(
  <QueryClientProvider client={new QueryClient()}>
    <TooltipProvider>
      <Fixture />
    </TooltipProvider>
  </QueryClientProvider>,
)
