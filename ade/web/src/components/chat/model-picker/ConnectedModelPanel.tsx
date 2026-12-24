import { useEffect, useMemo, useRef } from 'react'
import { useHarnessModels } from '@/hooks/use-harness-models'
import { useModelAccounts } from '@/hooks/use-provider-accounts-value'
import { useConversationsCtxOptional } from '@/lib/conversations-context'
import {
  BUILT_IN_HARNESS,
  DEFAULT_HARNESS_ID,
  type HarnessEntry,
  harnessPickable,
} from '@/lib/harnesses'
import type { ProviderListEntry } from '@/lib/models-catalog'
import { ProviderAccountsProvider } from '@/lib/provider-accounts'
import { playUiSound } from '@/lib/ui-sounds'
import { GENERAL_ANCHOR } from '@/pages/Configuration/lib/general-settings-index'
import { openGeneralSettingsRow } from '@/pages/Configuration/lib/reveal-general-row'
import type {
  ModelId,
  ModelOption,
  SpeedLevel,
  ThinkingLevel,
} from '@/types/chat'
import {
  type ModelPickerAutomatic,
  modellessCandidates,
  useModellessProviders,
} from '../model-picker-catalog'
import { effortOptionsFor, effortSupported } from '../reasoning-efforts'
import { effectiveSpeed, SpeedControl, speedOptionsFor } from '../SpeedControl'
import { ModelPanel } from './ModelPanel'
import type { HarnessList, ModelRowData } from './picker-list'
import type { HarnessChoice } from './types'
import { UnavailableModel } from './UnavailableModel'

/** The effort each model was last at in this chat, by harness and model. */
export type EffortMemory = Map<string, ThinkingLevel>

export interface ConnectedModelPanelProps {
  value: ModelId | null
  options: ModelOption[]
  /** The harness `options` belong to: the chat's. */
  harness?: string
  /** The other harnesses, when the picker chooses one too. */
  choice?: HarnessChoice
  /** Providers declared to the router; defaults to the chat context's. */
  providers?: ProviderListEntry[]
  thinkingLevel: ThinkingLevel
  /** A host that asks first answers with a promise of whether it took it. */
  onChange: (next: ModelId, thinkingLevel?: ThinkingLevel) => unknown
  onThinkingLevelChange: (next: ThinkingLevel) => void
  speed?: SpeedLevel
  /** Absent hides the speed switch. */
  onSpeedChange?: (next: SpeedLevel) => void
  showReasoningEffort?: boolean
  automatic?: ModelPickerAutomatic
  /** The chat's model while its provider is missing. */
  unavailableValue?: ModelId | null
  /** Why nothing can be changed here; the models can still be looked at. */
  lockedReason?: string | null
  /** A picked model is being checked: nothing else is taken meanwhile. */
  switching?: boolean
  onConfigureProvider?: (providerId: string) => void
  onAddProvider?: () => void
  onManage?: () => void
  onClose: () => void
  disabled?: boolean
  loading?: boolean
  phone?: boolean
  /** The host's, so that it outlives the panel. */
  effortMemory?: EffortMemory
  /** See `ModelPanelProps`. */
  startTab?: string
  onTabChange?: (tab: string) => void
}

/** `ModelPanel` with every harness's models read, and picks handed to the host. */
export function ConnectedModelPanel({
  value,
  options,
  harness = DEFAULT_HARNESS_ID,
  choice,
  providers,
  thinkingLevel,
  onChange,
  onThinkingLevelChange,
  speed,
  onSpeedChange,
  showReasoningEffort = true,
  automatic,
  unavailableValue,
  lockedReason,
  switching = false,
  onConfigureProvider,
  onAddProvider,
  onManage,
  onClose,
  disabled,
  loading,
  phone,
  effortMemory,
  startTab,
  onTabChange,
}: ConnectedModelPanelProps) {
  const ctx = useConversationsCtxOptional()
  const ownProviders = providers ?? ctx?.presentProviders ?? []
  const accounts = useModelAccounts(ownProviders)
  const modelless = useModellessProviders(
    modellessCandidates(ownProviders, options),
  )
  // A late answer must not close a picker that was opened again meanwhile.
  const mounted = useRef(true)
  useEffect(() => {
    mounted.current = true
    return () => {
      mounted.current = false
    }
  }, [])
  const closeIfOpen = () => {
    if (mounted.current) onClose()
  }
  const ownMemory = useRef<EffortMemory>(new Map())
  const remembered = effortMemory ?? ownMemory.current
  const memoryKey = (runner: string, id: ModelId) => `${runner}/${id}`
  const others = (choice?.entries ?? []).filter(({ id }) => id !== harness)
  const modelsOf = useHarnessModels(
    others
      .filter((entry) => harnessPickable(entry) && entry.capabilities.model)
      .map(({ id }) => id),
  )
  // Right after a pick in another harness the chat has not read its list yet;
  // the picker has, and goes on with it.
  const known = modelsOf(harness)
  const fresh = options.length === 0 && known.options.length > 0
  const own: HarnessList = {
    harness: ownEntry(harness, choice),
    options: fresh ? known.options : options,
    providers: fresh ? known.providers : ownProviders,
  }
  // In the catalogue's order, so the tabs don't trade places after a pick.
  const lists = choice
    ? choice.entries.map((entry) =>
        entry.id === harness ? own : { harness: entry, ...modelsOf(entry.id) },
      )
    : [own]
  if (!lists.includes(own)) lists.unshift(own)

  const selected = own.options.find((option) => option.id === value)
  const efforts = useMemo(() => effortOptionsFor(selected), [selected])
  const speeds = speedOptionsFor(selected)
  const effortFor = ({
    harness: runner,
    option,
    effort: own,
  }: ModelRowData) => {
    const effort =
      own ?? remembered.get(memoryKey(runner.id, option.id)) ?? 'default'
    return effortSupported(effortOptionsFor(option), effort)
      ? effort
      : 'default'
  }

  return (
    <ProviderAccountsProvider value={accounts}>
      <ModelPanel
        harness={harness}
        value={selected ? selected.id : null}
        lists={lists}
        stateOf={(id) =>
          id === harness
            ? loading && !fresh
              ? 'loading'
              : 'ready'
            : others.find((entry) => entry.id === id && harnessPickable(entry))
                  ?.capabilities.model
              ? modelsOf(id).state
              : 'ready'
        }
        choice={choice}
        lockedReason={lockedReason}
        switching={switching}
        modelless={modelless}
        efforts={efforts}
        thinkingLevel={thinkingLevel}
        onThinkingLevelChange={(next) => {
          playUiSound('tick')
          onThinkingLevelChange(next)
          if (!selected) return
          remembered.set(memoryKey(harness, selected.id), next)
        }}
        effortOf={effortFor}
        showEffort={showReasoningEffort}
        speed={
          onSpeedChange && speeds.length > 0 ? (
            <SpeedControl
              speeds={speeds}
              value={effectiveSpeed(selected, speed)}
              onChange={(next) => {
                playUiSound('tick')
                onSpeedChange(next)
              }}
              disabled={
                disabled || loading || switching || Boolean(lockedReason)
              }
              className="shrink-0 border-t border-edge px-3 py-1.5"
            />
          ) : null
        }
        onPick={(row) => {
          const { id } = row.option
          // The chat's own model is at the chat's effort, whatever its favorite says.
          const chosen = row.harness.id === harness && id === selected?.id
          const effort = chosen ? thinkingLevel : effortFor(row)
          const done =
            !showReasoningEffort || effortOptionsFor(row.option).length < 2
          // The model being left keeps its effort, for the way back.
          if (selected)
            remembered.set(memoryKey(harness, selected.id), thinkingLevel)
          remembered.set(memoryKey(row.harness.id, id), effort)
          playUiSound('switch')
          if (row.harness.id !== harness) {
            const asks = choice?.onPick(row.harness, id, effort).asks
            return { closes: asks || done || !row.harness.capabilities.effort }
          }
          const result = onChange(id, effort)
          const applyEffort = () => {
            if (effort !== thinkingLevel) onThinkingLevelChange(effort)
          }
          // A model switch in a started chat: the effort only once it is made.
          if (result instanceof Promise) {
            void result.then((accepted) => {
              if (accepted === true) applyEffort()
              // The host asks or says why, behind the picker.
              else closeIfOpen()
            }, closeIfOpen)
          } else applyEffort()
          return { closes: done }
        }}
        onPickHarness={(id) => {
          const entry = others.find((other) => other.id === id)
          if (!entry) return
          playUiSound('switch')
          choice?.onPick(entry, null, 'default')
        }}
        onClose={onClose}
        automatic={
          automatic && {
            label: automatic.label,
            onSelect: () => {
              playUiSound('switch')
              automatic.onSelect()
              onClose()
            },
          }
        }
        unavailable={
          unavailableValue ? (
            <UnavailableModel
              modelId={unavailableValue}
              providers={ownProviders}
              phone={phone}
            />
          ) : undefined
        }
        onConfigureProvider={onConfigureProvider}
        onAddProvider={onAddProvider}
        onManage={onManage}
        onManageHarnesses={() => {
          onClose()
          openGeneralSettingsRow([GENERAL_ANCHOR.harnesses])
        }}
        onRetryXai={ctx ? () => ctx.refreshModels('xai') : undefined}
        disabled={disabled}
        phone={phone}
        startTab={startTab}
        onTabChange={onTabChange}
      />
    </ProviderAccountsProvider>
  )
}

/** The chat's harness; without a catalogue iii, or a bare entry for an agent. */
function ownEntry(
  harness: string,
  choice: HarnessChoice | undefined,
): HarnessEntry {
  return (
    choice?.entries.find(({ id }) => id === harness) ??
    (harness === DEFAULT_HARNESS_ID
      ? BUILT_IN_HARNESS
      : { ...BUILT_IN_HARNESS, id: harness, name: harness, worker: harness })
  )
}
