import { useEffect, useState } from 'react'
import { ChatSettingsSheet } from '../src/components/chat/ChatSettingsSheet'
import {
  ModelPicker,
  type ModelPickerProps,
} from '../src/components/chat/ModelPicker'
import type { ModelOption, SpeedLevel, ThinkingLevel } from '../src/types/chat'

const query = new URLSearchParams(window.location.search)
const EFFORTS = ['low', 'medium', 'high', 'xhigh'].map((effort) => ({ effort }))
// `levels` gives every model these instead, and `option` one under them.
const optionDescriptors: ModelOption['optionDescriptors'] = query.has('levels')
  ? [
      {
        id: 'effort',
        label: 'Reasoning',
        type: 'select',
        role: 'reasoning',
        options: (query.get('levels') ?? '').split(',').map((label) => ({
          id: label.toLowerCase(),
          label,
          description: 'Keep working on long-running tasks',
        })),
      },
      ...(query.has('option')
        ? [
            {
              id: 'contextWindow',
              label: 'Context window',
              type: 'select' as const,
              options: [
                { id: '200k', label: '200k', isDefault: true },
                { id: '1m', label: '1M' },
              ],
            },
          ]
        : []),
    ]
  : undefined

const PROVIDERS = [
  ['acme', 'Acme', 14],
  ['borealis', 'Borealis', 9],
  ['cobalt', 'Cobalt', 3],
] as const

const options: ModelOption[] = PROVIDERS.flatMap(([id, name, count]) =>
  Array.from({ length: count }, (_, index) => ({
    id: `${id}::model-${index + 1}`,
    label: `${name} model ${index + 1}`,
    // Every third model has a fixed effort, so the effort row changes too.
    ...(index % 3 === 2
      ? { supportsThinking: false }
      : { supportsThinking: true, reasoningEfforts: EFFORTS }),
    speeds: [{ speed: 'fast' }],
    optionDescriptors,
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

/**
 * The console's own picker on made-up models. `at` puts the trigger near the
 * top, where the popup has no room above it (`top`); holds its left edge, so a
 * longer label moves its right one (`left`); lets it fill the row, as a form
 * field does (`wide`); or shows the phone's chat settings (`sheet`).
 */
export function ConsolePicker({ at }: { at: string }) {
  const [value, setValue] = useState('acme::model-1')
  const [effort, setEffort] = useState<ThinkingLevel>('medium')
  const [speed, setSpeed] = useState<SpeedLevel>('standard')
  const [modelOptions, setModelOptions] =
    useState<ModelPickerProps['modelOptions']>()
  // `ask` opens the picker on those words, as a command in the chat does.
  const ask = query.get('ask')
  const [openRequest, setOpenRequest] = useState(0)
  useEffect(() => {
    if (ask !== null) setOpenRequest(1)
  }, [ask])
  if (at === 'sheet') {
    return (
      <ChatSettingsSheet
        open
        onOpenChange={() => {}}
        model={value}
        modelOptions={options}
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
        options={options}
        providers={providers}
        thinkingLevel={effort}
        onChange={setValue}
        onThinkingLevelChange={setEffort}
        speed={speed}
        onSpeedChange={setSpeed}
        modelOptions={modelOptions}
        onModelOptionsChange={setModelOptions}
        showRefresh={false}
        openRequest={openRequest}
        openQuery={ask ?? undefined}
        triggerAppearance={at === 'wide' ? 'default' : 'subtle'}
        className={at === 'wide' ? 'w-full' : undefined}
      />
    </main>
  )
}
