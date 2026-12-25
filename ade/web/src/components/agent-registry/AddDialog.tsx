import { type ReactNode, useEffect, useState } from 'react'
import { Dialog } from '@/components/shadcn/dialog'
import { FormDialogContent, FormDialogTitle } from '@/components/ui/FormDialog'
import * as W from '@/lib/agent-registry-words'
import { getDefaultBackend } from '@/lib/backend'
import { type AcpAgentRow, listAcpAgents } from '@/lib/backend/acp-sign-in'
import { useChatCapabilities } from '@/lib/chat-capabilities'
import { DEFAULT_HARNESS_ID, useHarnessCatalog } from '@/lib/harnesses'
import { requestModelLibrary } from '@/lib/model-library/open'
import { AddStep, type Waiting } from './AddStep'
import { AgentPage, type Opened } from './AgentPage'
import { InstallView } from './InstallView'
import { UseView } from './UseView'
import type { InstalledAgentsStore } from './use-installed-agents'
import { useRegistrySearch } from './use-registry-search'

interface Props {
  store: InstalledAgentsStore
  /** One agent instead of the list: its update, its install, its new version. */
  start: Opened | null
  /** Chats use another version now. */
  onUsed: () => Promise<void>
  onSignIn: (row: AcpAgentRow) => void
  onClose: () => void
}

/**
 * T3 Code's one dialog for everything one can add: what waits on this
 * computer, agents and model providers. An agent of the registry then has a
 * page about it, its install, and the yes to use it in chats. Closing it
 * stops nothing: the install goes on, and its row in Settings opens it again.
 * Mounted while it is open, so it always starts anew.
 */
export function AddDialog(props: Props) {
  return (
    <Dialog open onOpenChange={(open) => !open && props.onClose()}>
      <FormDialogContent className="flex max-h-[min(44rem,calc(100dvh-2rem))] flex-col overflow-hidden [--dialog-max-width:38rem]">
        <Views {...props} />
      </FormDialogContent>
    </Dialog>
  )
}

/** The harnesses this computer has that can't run a chat yet. */
function useWaiting(active: boolean): Waiting[] {
  const caps = useChatCapabilities(getDefaultBackend().id === 'real')
  const catalog = useHarnessCatalog(active && caps.harnesses)
  const [agents, setAgents] = useState<AcpAgentRow[]>([])
  const asks = active && caps.agentSignIn
  useEffect(() => {
    if (!asks) return
    let over = false
    listAcpAgents().then(
      (rows) => !over && setAgents(rows),
      () => {},
    )
    return () => {
      over = true
    }
  }, [asks])
  if (!active || !caps.harnesses) return []
  return catalog.harnesses
    .map((harness) => ({
      harness,
      agent: agents.find((agent) => agent.harness === harness.id),
    }))
    .filter(
      ({ harness, agent }) =>
        harness.id !== DEFAULT_HARNESS_ID &&
        (harness.state !== 'ready' || agent?.canSignIn),
    )
}

function Views({ store, start, onUsed, onSignIn, onClose }: Props) {
  const caps = useChatCapabilities(getDefaultBackend().id === 'real')
  const search = useRegistrySearch(start === null && caps.agentRegistry)
  const waiting = useWaiting(start === null)
  const { list } = search
  const { again } = store
  // The worker knows the list now, and with it the new versions.
  useEffect(() => {
    if (list) again()
  }, [list, again])
  const [opened, setOpened] = useState(start)
  /** The version this window shows to its end: reads after it change the lists. */
  const [used, setUsed] = useState<string | null>(null)

  if (!opened) {
    return (
      <View title={W.ADD}>
        <AddStep
          search={search}
          agents={caps.agentRegistry}
          waiting={waiting}
          added={new Set(store.agents.map((agent) => agent.id))}
          onPick={({ id, name, npm }) =>
            setOpened({ id, name, npm, now: null })
          }
          onSignIn={onSignIn}
          onConfigureProvider={(providerId) => {
            onClose()
            requestModelLibrary({ view: 'provider', providerId })
          }}
          onProviders={() => {
            onClose()
            requestModelLibrary()
          }}
        />
      </View>
    )
  }
  const { id, name } = opened
  const install = store.installs[id]
  const agent = store.agents.find((agent) => agent.id === id)
  const version = used
    ? [agent?.next, agent?.now].find((v) => v?.fingerprint === used)
    : install
      ? install.step === 'done' && agent?.next
      : opened.use && agent?.next
  if (agent && version) {
    return (
      <View title={`${version.name} ${version.version}`}>
        <UseView
          key={version.fingerprint}
          agent={agent}
          version={version}
          onUsed={async () => {
            setUsed(version.fingerprint)
            store.drop(id)
            await onUsed()
          }}
          onSignIn={onSignIn}
          onClose={onClose}
        />
      </View>
    )
  }
  if (install) {
    const failed = install.step === 'failed'
    return (
      <View title={failed ? `${name} wasn’t installed` : `Installing ${name}`}>
        <InstallView
          key={install.fingerprint}
          install={install}
          now={agent?.now?.version ?? null}
          onChange={store.put}
          onStopped={() => {
            store.drop(id)
          }}
          onAgain={() => store.dismiss(install)}
          onClose={onClose}
        />
      </View>
    )
  }
  return (
    <View title={`${opened.now ? 'Update' : 'Add'} ${name}`}>
      <AgentPage
        opened={opened}
        onInstall={store.put}
        onBack={start ? undefined : () => setOpened(null)}
      />
    </View>
  )
}

function View({ title, children }: { title: string; children: ReactNode }) {
  return (
    <>
      <div className="pt-5 pr-12 pb-4 pl-5">
        <FormDialogTitle>{title}</FormDialogTitle>
      </div>
      {children}
    </>
  )
}
