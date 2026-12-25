import { Ellipsis } from '@iii-workers/icons'
import { useState } from 'react'
import { AddAgentDialog } from '@/components/agent-registry/AddAgentDialog'
import type { Opened } from '@/components/agent-registry/AgentPage'
import {
  isRunning,
  useInstalledAgents,
} from '@/components/agent-registry/use-installed-agents'
import { HarnessMark } from '@/components/chat/HarnessMark'
import { Button } from '@/components/shadcn/button'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from '@/components/shadcn/dropdown-menu'
import { useConfirm } from '@/components/ui/ConfirmDialog'
import * as W from '@/lib/agent-registry-words'
import {
  goBackTo,
  type Install,
  type InstalledAgent,
  removeAgent,
} from '@/lib/backend/acp-registry'
import type { AcpAgentRow } from '@/lib/backend/acp-sign-in'
import { useConversationsCtxOptional } from '@/lib/conversations-context'
import { errText } from '@/lib/errors'
import { conversationHarnessId } from '@/lib/harnesses'
import {
  SettingsList,
  SettingsRow,
  SettingsSection,
} from '../components/primitives'
import { GENERAL_ANCHOR } from '../lib/general-settings-index'

/**
 * Settings › Agents from the registry: adds one, and updates, takes back and
 * removes those iii installed. They run chats like the harnesses above.
 */
export function RegistryAgentsSection({
  onChanged,
  onSignIn,
}: {
  /** The list of harnesses is another one now. */
  onChanged: () => void
  onSignIn: (row: AcpAgentRow) => void
}) {
  const store = useInstalledAgents()
  const chats = useConversationsCtxOptional()?.conversations ?? []
  const [open, setOpen] = useState<{ start: Opened | null } | null>(null)
  const [busy, setBusy] = useState<Record<string, boolean>>({})
  const [errors, setErrors] = useState<Record<string, string | undefined>>({})
  const { confirm, dialog } = useConfirm()

  const changed = async () => {
    onChanged()
    await store.reload()
  }
  const change = async (id: string, work: () => Promise<void>) => {
    setBusy((all) => ({ ...all, [id]: true }))
    setErrors((all) => ({ ...all, [id]: undefined }))
    try {
      await work()
    } catch (failure) {
      setErrors((all) => ({ ...all, [id]: errText(failure) }))
    } finally {
      // Also after an error: the answer can have been lost on its way.
      await changed().catch(() => {})
      setBusy((all) => ({ ...all, [id]: false }))
    }
  }
  const remove = async (agent: InstalledAgent, name: string) => {
    const harness = `acp-${agent.agent}`
    const used = chats.filter((c) => conversationHarnessId(c) === harness)
    const yes = await confirm({
      title: W.removeTitle(name),
      description: W.removeBody(name, used.length),
      confirmLabel: 'Remove',
      cancelLabel: 'Keep it',
      tone: 'danger',
    })
    if (!yes) return
    await change(agent.id, async () => {
      await removeAgent(agent.id)
      store.drop(agent.id)
    })
  }

  // A first install has no agent yet.
  const alone = Object.values(store.installs).filter(
    ({ id }) => !store.agents.some((agent) => agent.id === id),
  )
  const show = (start: Opened | null) => setOpen({ start })
  return (
    <SettingsSection
      id={GENERAL_ANCHOR.registryAgents}
      title={W.SECTION}
      description={W.SECTION_ABOUT}
    >
      <SettingsList>
        {store.agents.map((agent) => (
          <AgentRow
            key={agent.id}
            agent={agent}
            install={store.installs[agent.id]}
            busy={busy[agent.id] === true}
            error={errors[agent.id]}
            onOpen={show}
            onBack={(fingerprint) =>
              void change(agent.id, () => goBackTo(agent.id, fingerprint))
            }
            onRemove={(name) => void remove(agent, name)}
            onDismiss={store.dismiss}
          />
        ))}
        {alone.map((install) => (
          <InstallRow
            key={install.id}
            install={install}
            onOpen={() =>
              show({
                id: install.id,
                name: install.name,
                npm: install.npm,
                now: null,
              })
            }
            onDismiss={() => store.dismiss(install)}
          />
        ))}
        {store.problem ? (
          <SettingsRow
            label={W.UNREAD}
            description={<span role="alert">{store.problem.text}</span>}
            action={
              <Button type="button" variant="outline" onClick={store.again}>
                Try again
              </Button>
            }
          />
        ) : null}
        <SettingsRow
          label="Another agent"
          description="Search the registry by name, or look through all of it."
          action={
            <Button type="button" variant="outline" onClick={() => show(null)}>
              {W.ADD}
            </Button>
          }
        />
      </SettingsList>
      {dialog}
      {open ? (
        <AddAgentDialog
          store={store}
          start={open.start}
          onUsed={changed}
          onSignIn={(row) => {
            setOpen(null)
            onSignIn(row)
          }}
          onClose={() => setOpen(null)}
        />
      ) : null}
    </SettingsSection>
  )
}

/** How an install stands, in a few words for its row. */
function stands(install: Install): string {
  switch (install.step) {
    case 'downloading':
      return install.size
        ? `Downloading ${install.version}, ${Math.min(100, Math.floor((install.bytes / install.size) * 100))} %`
        : `Downloading ${install.version}`
    case 'unsigned':
      return `${W.UNSIGNED_TITLE}. It waits for your answer.`
    case 'failed':
      return `${install.version} wasn’t installed. ${install.problem ?? ''}`
    default:
      return `Installing ${install.version}`
  }
}

function InstallRow({
  install,
  onOpen,
  onDismiss,
}: {
  install: Install
  onOpen: () => void
  onDismiss: () => void
}) {
  const failed = install.step === 'failed'
  return (
    <SettingsRow
      data-registry-agent={install.id}
      label={<Name id={install.id} name={install.name} />}
      description={
        <span className={failed ? 'text-alert' : undefined}>
          {stands(install)}
        </span>
      }
      control={
        <Button
          type="button"
          variant="outline"
          aria-label={`Show the install of ${install.name}`}
          onClick={onOpen}
        >
          Show
        </Button>
      }
      action={
        failed ? (
          <Button
            type="button"
            variant="quiet"
            aria-label={`Dismiss the failed install of ${install.name}`}
            onClick={onDismiss}
          >
            Dismiss
          </Button>
        ) : undefined
      }
    />
  )
}

function AgentRow({
  agent,
  install,
  busy,
  error,
  onOpen,
  onBack,
  onRemove,
  onDismiss,
}: {
  agent: InstalledAgent
  install: Install | undefined
  busy: boolean
  error: string | undefined
  onOpen: (opened: Opened) => void
  onBack: (fingerprint: string) => void
  onRemove: (name: string) => void
  onDismiss: (install: Install) => void
}) {
  const { id, now, before, next, listed } = agent
  const name = (now ?? next ?? before)?.name || id
  const opened = { id, name, npm: agent.npm, now: now?.version ?? null }
  const moves = install && install.step !== 'done'
  const text = moves
    ? stands(install)
    : next
      ? now
        ? `${next.version} is installed and waits for you. Chats use ${now.version}.`
        : 'Installed. No chat uses it before you say so.'
      : null
  return (
    <SettingsRow
      data-registry-agent={id}
      label={
        <Name
          id={id}
          name={name}
          version={
            now && listed && !next
              ? `${now.version} → ${listed}`
              : (now ?? next)?.version
          }
        />
      }
      description={
        <>
          {text ? (
            <span
              className={install?.step === 'failed' ? 'text-alert' : undefined}
            >
              {text}
            </span>
          ) : (
            now?.address
          )}
          {error ? (
            <span role="alert" className="block text-alert">
              {error}
            </span>
          ) : null}
        </>
      }
      control={
        moves ? (
          <Button
            type="button"
            variant="outline"
            aria-label={`Show the install of ${name}`}
            onClick={() => onOpen(opened)}
          >
            Show
          </Button>
        ) : next ? (
          <Button
            type="button"
            variant="outline"
            disabled={busy}
            aria-label={`${W.takeLabel(next.version, now?.version ?? null)}: ${name}`}
            onClick={() => onOpen({ ...opened, use: true })}
          >
            {W.takeLabel(next.version, now?.version ?? null)}
          </Button>
        ) : listed ? (
          <Button
            type="button"
            variant="outline"
            aria-label={`Update ${name}`}
            disabled={busy}
            onClick={() => onOpen(opened)}
          >
            Update
          </Button>
        ) : undefined
      }
      action={
        <DropdownMenu>
          <DropdownMenuTrigger
            render={
              <Button
                type="button"
                variant="quiet"
                size="icon"
                disabled={busy}
                aria-label={`More for ${name}`}
              />
            }
          >
            <Ellipsis aria-hidden />
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end" className="min-w-44">
            {install?.step === 'failed' ? (
              <DropdownMenuItem onClick={() => onDismiss(install)}>
                Dismiss the failed install
              </DropdownMenuItem>
            ) : null}
            {before && !(install && isRunning(install)) ? (
              <DropdownMenuItem onClick={() => onBack(before.fingerprint)}>
                Go back to {before.version}
              </DropdownMenuItem>
            ) : null}
            <DropdownMenuItem
              variant="destructive"
              onClick={() => onRemove(name)}
            >
              Remove
            </DropdownMenuItem>
          </DropdownMenuContent>
        </DropdownMenu>
      }
    />
  )
}

function Name({
  id,
  name,
  version,
}: {
  id: string
  name: string
  version?: string
}) {
  return (
    <span className="flex min-w-0 items-center gap-2">
      <HarnessMark harness={{ id, name }} />
      <span className="truncate">{name}</span>
      {version ? (
        <span className="truncate text-sm font-normal text-ink-faint tabular-nums">
          {version}
        </span>
      ) : null}
    </span>
  )
}
