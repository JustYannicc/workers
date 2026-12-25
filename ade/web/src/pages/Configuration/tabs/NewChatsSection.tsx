import { RotateCcw } from '@iii-workers/icons'
import { useEffect, useState } from 'react'
import {
  DefaultModelPicker,
  useSelectionNote,
} from '@/components/chat/DefaultModelPicker'
import { IconButton } from '@/components/ui/IconButton'
import { useChatSettings } from '@/hooks/use-chat-settings'
import { getDefaultBackend } from '@/lib/backend'
import { useChatCapabilities } from '@/lib/chat-capabilities'
import { errText } from '@/lib/errors'
import { type HarnessCatalog, useHarnessCatalog } from '@/lib/harnesses'
import {
  type ModelSelection,
  type NewChats,
  parseNewChats,
  readPersonOnly,
} from '@/lib/new-chats'
import {
  SettingsList,
  SettingsRow,
  SettingsSection,
} from '../components/primitives'
import { GENERAL_ANCHOR } from '../lib/general-settings-index'

function ModelRow({
  id,
  label,
  description,
  none,
  hint,
  selection,
  catalog,
  onSave,
}: {
  id: string
  label: string
  description: string
  /** What no model is called here. */
  none: string
  /** What else is to be known of the one that is set. */
  hint?: string | null
  selection: ModelSelection | null
  catalog: HarnessCatalog
  onSave: (next: ModelSelection | null) => Promise<void>
}) {
  const [error, setError] = useState<string | null>(null)
  const why = useSelectionNote(selection, catalog)
  const save = (next: ModelSelection | null) => {
    setError(null)
    onSave(next).catch((err) => {
      // The harness's own words, without the code before them.
      const said = (err as { message?: unknown } | null)?.message
      setError(`Not saved: ${typeof said === 'string' ? said : errText(err)}`)
    })
  }
  return (
    <SettingsRow
      id={id}
      label={label}
      description={description}
      meta={
        error ? (
          <span role="alert" className="text-alert">
            {error}
          </span>
        ) : (
          (why ?? hint)
        )
      }
      control={
        <DefaultModelPicker
          selection={selection}
          onChange={save}
          catalog={catalog}
          automatic={{ label: none, onSelect: () => save(null) }}
          note={why}
          className="w-64 max-w-full"
        />
      }
      action={
        selection ? (
          <IconButton
            label={`Reset ${label.toLowerCase()}`}
            onClick={() => save(null)}
          >
            <RotateCcw aria-hidden className="size-4" />
          </IconButton>
        ) : undefined
      }
    />
  )
}

/**
 * Whether the default's level counts only in chats a person starts. The
 * harness says so. A pick shows before it is stored: `settings` is a new
 * object again with the harness's answer, and then it is asked once more.
 */
function useLevelForPeopleOnly(settings: object | null): boolean {
  const [ids, setIds] = useState<string[]>([])
  useEffect(() => {
    if (!parseNewChats(settings)?.default) {
      setIds([])
      return
    }
    let open = true
    readPersonOnly().then(
      (next) => open && setIds(next),
      () => {
        // Nothing is said then; the setting itself still works.
      },
    )
    return () => {
      open = false
    }
  }, [settings])
  return ids.includes('effort')
}

/**
 * Settings › New chats: the model they start on and the one that stands in
 * for it, as in T3 Code. Renders only on a harness that keeps them.
 */
export function NewChatsSection() {
  const real = getDefaultBackend().id === 'real'
  const caps = useChatCapabilities(real)
  const catalog = useHarnessCatalog(caps.harnesses)
  const { settings, newChats, setNewChats } = useChatSettings(real)
  const peopleOnly = useLevelForPeopleOnly(settings)
  if (!newChats) return null
  const save = (key: keyof NewChats) => (next: ModelSelection | null) =>
    setNewChats({ [key]: next })
  return (
    <SettingsSection id={GENERAL_ANCHOR.newChats} title="New chats">
      <SettingsList>
        <ModelRow
          id={GENERAL_ANCHOR.defaultModel}
          label="Model"
          description={
            newChats.default
              ? 'Default model for new chats. Projects can override it.'
              : 'Default model for new chats. Automatic takes the one you used last. Projects can override it.'
          }
          none="Automatic"
          hint={
            peopleOnly
              ? 'Schedules and chats started by agents use the model’s own level.'
              : null
          }
          selection={newChats.default}
          catalog={catalog}
          onSave={save('default')}
        />
        <ModelRow
          id={GENERAL_ANCHOR.fallbackModel}
          label="Fallback model"
          description="Used for new chats when the default model's provider is out of usage."
          none="None"
          selection={newChats.fallback}
          catalog={catalog}
          onSave={save('fallback')}
        />
      </SettingsList>
    </SettingsSection>
  )
}
