import { type ReactNode, useEffect, useState } from 'react'
import { Dialog } from '@/components/shadcn/dialog'
import { FormDialogContent, FormDialogTitle } from '@/components/ui/FormDialog'
import * as W from '@/lib/agent-registry-words'
import type { AcpAgentRow } from '@/lib/backend/acp-sign-in'
import { AgentPage, type Opened } from './AgentPage'
import { InstallView } from './InstallView'
import { RegistrySearchStep } from './RegistrySearchStep'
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
 * Adds an agent of the public registry: T3 Code's search, then a page about
 * the agent, its install, and the yes to use it in chats. Closing it stops
 * nothing: the install goes on, and its row in Settings opens it again.
 * Mounted while it is open, so it always starts anew.
 */
export function AddAgentDialog(props: Props) {
  return (
    <Dialog open onOpenChange={(open) => !open && props.onClose()}>
      <FormDialogContent className="flex max-h-[min(44rem,calc(100dvh-2rem))] flex-col overflow-hidden [--dialog-max-width:38rem]">
        <Views {...props} />
      </FormDialogContent>
    </Dialog>
  )
}

function Views({ store, start, onUsed, onSignIn, onClose }: Props) {
  const search = useRegistrySearch(start === null)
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
        <RegistrySearchStep
          search={search}
          added={new Set(store.agents.map((agent) => agent.id))}
          onPick={({ id, name, npm }) =>
            setOpened({ id, name, npm, now: null })
          }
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
