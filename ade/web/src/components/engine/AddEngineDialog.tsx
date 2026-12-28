import type { LucideIcon } from '@iii-workers/icons'
import { CircleAlert, Cloud, Save, Server } from '@iii-workers/icons'
import { useEffect, useId, useRef, useState } from 'react'
import { Button } from '@/components/shadcn/button'
import { Dialog, DialogFooter } from '@/components/shadcn/dialog'
import { Input } from '@/components/shadcn/input'
import { Tabs, TabsList, TabsTrigger } from '@/components/shadcn/tabs'
import {
  FormDialogContent,
  FormDialogDescription,
  FormDialogTitle,
} from '@/components/ui/FormDialog'
import { useMounted } from '@/hooks/use-mounted'
import { alreadyListed, engineAt, splitToken } from '@/lib/edit-engine'
import { engineWithId, noteEngineId } from '@/lib/engine-ids'
import { checkEngine, switchEngine } from '@/lib/engine-switch'
import {
  defaultEngineName,
  type EngineChoice,
  engineChoice,
  loadSavedEngines,
  mixedContentError,
  NOT_SAVED,
  newEngineId,
  parseEngineAddress,
  type SavedEngine,
  upsertSavedEngine,
} from '@/lib/engines'
import { CloudPanel } from './CloudPanel'
import { EngineField } from './EngineField'

type Source = 'address' | 'cloud'

const SOURCE_OPTIONS: { value: Source; label: string; icon: LucideIcon }[] = [
  { value: 'address', label: 'Address', icon: Server },
  { value: 'cloud', label: 'iii Cloud', icon: Cloud },
]

interface Draft {
  address: string
  name: string
  token: string
  namespace: string
}

const EMPTY: Draft = { address: '', name: '', token: '', namespace: '' }

type Phase =
  | { kind: 'editing' }
  | { kind: 'checking' }
  /** The check failed: say why, and offer to keep it for later. */
  | { kind: 'failed'; message: string }
  /** It answers, and is one of the list under another address. */
  | { kind: 'known'; as: EngineChoice; add: () => void }

/**
 * Add an engine the way the iii app's "Add environment" does: an address,
 * a name, and the optional namespace; plus an access token, since a browser
 * cannot send the `Authorization` header a CLI or the app would. The engine
 * is checked first, then this tab switches to it. The iii Cloud source signs
 * in and opens one of the team's computers instead (`CloudPanel`).
 */
export function AddEngineDialog({
  open,
  onOpenChange,
  onSwitch,
}: {
  open: boolean
  onOpenChange: (open: boolean) => void
  /** This tab is about to switch to the engine it added. */
  onSwitch?: () => void
}) {
  const ids = useId()
  const [draft, setDraft] = useState<Draft>(EMPTY)
  const [phase, setPhase] = useState<Phase>({ kind: 'editing' })
  const [error, setError] = useState<string | null>(null)
  const [source, setSource] = useState<Source>('address')
  const addressRef = useRef<HTMLInputElement>(null)
  const alertRef = useRef<HTMLDivElement>(null)
  const mounted = useMounted()

  useEffect(() => {
    if (!open) return
    setSource('address')
    setDraft(EMPTY)
    setPhase({ kind: 'editing' })
    setError(null)
  }, [open])

  const failed = phase.kind === 'failed'
  // A failure lands below the fields: bring it into view.
  useEffect(() => {
    if (failed || error) alertRef.current?.scrollIntoView({ block: 'nearest' })
  }, [failed, error])

  const edit = (patch: Partial<Draft>) => {
    setDraft((d) => ({ ...d, ...patch }))
    setError(null)
    if (phase.kind !== 'checking') setPhase({ kind: 'editing' })
  }

  /** The engine the form describes, or why it can't be one. */
  const build = (): SavedEngine | string => {
    const parsed = parseEngineAddress(draft.address)
    if (!parsed.ok) return parsed.error
    const insecure = mixedContentError(parsed.url)
    if (insecure) return insecure
    // A token pasted with the address belongs in its own field.
    const { url, token: pasted } = splitToken(parsed.url)
    const taken = engineAt(url, loadSavedEngines())
    if (taken) return alreadyListed(taken)
    const name = draft.name.trim() || defaultEngineName(url)
    const token = draft.token.trim() || pasted
    const namespace = draft.namespace.trim()
    return {
      id: newEngineId(),
      name,
      url,
      ...(token ? { token } : {}),
      ...(namespace ? { namespace } : {}),
      addedAt: Date.now(),
    }
  }

  const connect = async () => {
    const engine = build()
    if (typeof engine === 'string') {
      setError(engine)
      addressRef.current?.focus()
      return
    }
    setPhase({ kind: 'checking' })
    const result = await checkEngine(engine)
    // The person left meanwhile: nothing is added behind their back.
    if (!mounted.current) return
    if (!result.ok) {
      setPhase({ kind: 'failed', message: result.message })
      return
    }
    const checked = result.namespace
      ? { ...engine, namespace: result.namespace }
      : engine
    const add = (saved: SavedEngine) => {
      if (!upsertSavedEngine(saved)) {
        setPhase({ kind: 'failed', message: NOT_SAVED })
        return
      }
      noteEngineId(saved, result.engineId)
      goTo(engineChoice(saved))
    }
    const as = engineWithId(result.engineId)
    if (!as) {
      add(checked)
      return
    }
    // Whoever answers here may only pass on what that engine says. So the new
    // one looks alike and still tells its address, and it gets nothing that
    // opens the other.
    const alike = {
      ...checked,
      ...(draft.name.trim() || (as.home && !as.renamed)
        ? {}
        : { name: `${as.name} (${new URL(checked.url).host})` }),
      ...(as.saved?.icon ? { icon: as.saved.icon } : {}),
    }
    setPhase({ kind: 'known', as, add: () => add(alike) })
  }

  const goTo = (engine: EngineChoice) => {
    onOpenChange(false)
    onSwitch?.()
    void switchEngine(engine)
  }

  const keepForLater = () => {
    const engine = build()
    if (typeof engine === 'string') {
      setError(engine)
      return
    }
    if (!upsertSavedEngine(engine)) {
      setError(NOT_SAVED)
      return
    }
    onOpenChange(false)
  }

  const checking = phase.kind === 'checking'

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!checking) onOpenChange(next)
      }}
    >
      <FormDialogContent
        data-add-engine
        className="w-[min(30rem,calc(100vw-2rem))] [--dialog-max-width:30rem]"
        initialFocus={addressRef}
      >
        <form
          noValidate
          aria-busy={checking || undefined}
          onSubmit={(event) => {
            event.preventDefault()
            if (!checking && source === 'address') void connect()
          }}
          className="flex max-h-[min(40rem,calc(100dvh-2rem))] flex-col"
        >
          <div className="flex min-h-0 flex-col gap-4 overflow-y-auto p-5">
            <div className="flex flex-col gap-1 pr-8">
              <FormDialogTitle>Add engine</FormDialogTitle>
              <FormDialogDescription>
                Connect to an iii engine on any machine or on iii Cloud.
              </FormDialogDescription>
            </div>
            {/* Two ways in, one track: the raised tab is where the engine is. */}
            <Tabs
              value={source}
              onValueChange={(next) => {
                setSource(next as Source)
                setError(null)
                setPhase({ kind: 'editing' })
              }}
            >
              <TabsList
                variant="default"
                aria-label="Where the engine is"
                className="w-full"
              >
                {SOURCE_OPTIONS.map(({ value, label, icon: Icon }) => (
                  <TabsTrigger
                    key={value}
                    value={value}
                    // Locked while an address is checked: leaving would let
                    // the check finish and switch after the dialog closed.
                    disabled={checking}
                  >
                    <Icon aria-hidden />
                    {label}
                  </TabsTrigger>
                ))}
              </TabsList>
            </Tabs>
            {source === 'cloud' ? (
              <CloudPanel
                onDone={() => {
                  onOpenChange(false)
                  onSwitch?.()
                }}
              />
            ) : (
              <>
                <EngineField
                  id={`${ids}-address`}
                  label="Address"
                  hint="A host alone uses port 49134."
                >
                  <Input
                    ref={addressRef}
                    id={`${ids}-address`}
                    name="engine-address"
                    inputMode="url"
                    autoComplete="off"
                    autoCapitalize="off"
                    spellCheck={false}
                    placeholder="ws://127.0.0.1:49134"
                    value={draft.address}
                    aria-invalid={error ? true : undefined}
                    aria-describedby={`${ids}-address-hint`}
                    disabled={checking}
                    onChange={(e) => edit({ address: e.target.value })}
                  />
                </EngineField>
                <EngineField
                  id={`${ids}-name`}
                  label="Name"
                  hint="Leave empty to name it after the address."
                >
                  <Input
                    id={`${ids}-name`}
                    name="engine-name"
                    autoComplete="off"
                    placeholder="Optional"
                    value={draft.name}
                    aria-describedby={`${ids}-name-hint`}
                    disabled={checking}
                    onChange={(e) => edit({ name: e.target.value })}
                  />
                </EngineField>
                <EngineField
                  id={`${ids}-token`}
                  label="Access token"
                  hint="Only if the engine asks for one. Kept in this browser."
                >
                  <Input
                    id={`${ids}-token`}
                    name="engine-token"
                    type="password"
                    autoComplete="off"
                    placeholder="Optional"
                    value={draft.token}
                    aria-describedby={`${ids}-token-hint`}
                    disabled={checking}
                    onChange={(e) => edit({ token: e.target.value })}
                  />
                </EngineField>
                <EngineField
                  id={`${ids}-namespace`}
                  label="Namespace"
                  hint="Leave empty to use the engine’s own."
                >
                  <Input
                    id={`${ids}-namespace`}
                    name="engine-namespace"
                    autoComplete="off"
                    autoCapitalize="off"
                    spellCheck={false}
                    placeholder="Found when you connect"
                    value={draft.namespace}
                    aria-describedby={`${ids}-namespace-hint`}
                    disabled={checking}
                    onChange={(e) => edit({ namespace: e.target.value })}
                  />
                </EngineField>
              </>
            )}
            {source === 'address' && (error || phase.kind === 'failed') ? (
              <div>
                <div
                  ref={alertRef}
                  role="alert"
                  data-add-engine-error
                  className="flex scroll-mb-5 gap-2.5 rounded-lg border border-destructive/30 bg-destructive/10 p-3 font-inter text-sm font-normal"
                >
                  <CircleAlert
                    aria-hidden
                    className="mt-0.5 size-4 shrink-0 text-destructive"
                  />
                  <div className="flex min-w-0 flex-1 flex-col gap-2.5">
                    <p className="text-ink text-pretty">
                      {error ?? (phase.kind === 'failed' ? phase.message : '')}
                    </p>
                    {phase.kind === 'failed' && !error ? (
                      <Button
                        type="button"
                        variant="secondary"
                        size="sm"
                        className="self-start"
                        onClick={keepForLater}
                      >
                        <Save aria-hidden className="size-4" />
                        Save without connecting
                      </Button>
                    ) : null}
                  </div>
                </div>
              </div>
            ) : null}
          </div>
          {source === 'address' && phase.kind === 'known' ? (
            <div
              ref={alertRef}
              role="status"
              data-add-engine-known
              className="mx-5 mt-3 mb-5 flex flex-col gap-2.5 rounded-lg border bg-muted p-3 font-inter text-sm font-normal"
            >
              <p className="text-ink text-pretty">
                {phase.as.home
                  ? 'This address answers as the engine this ADE runs on.'
                  : `This address answers as an engine you have: ${phase.as.name} (${phase.as.address})${phase.as.saved?.off ? ', switched off' : ''}.`}
              </p>
              <p className="text-muted-foreground text-pretty">
                Only add it if you know this address.
              </p>
              <Button
                type="button"
                variant="secondary"
                size="sm"
                className="self-start"
                onClick={phase.add}
              >
                Add this address too
              </Button>
            </div>
          ) : null}
          {/* Closing is the X at the top: the footer only holds the action. */}
          {source === 'address' ? (
            <DialogFooter className="m-0 shrink-0">
              {phase.kind === 'known' && !phase.as.saved?.off ? (
                <Button
                  key="known"
                  type="button"
                  size="lg"
                  onClick={() => goTo(phase.as)}
                >
                  {phase.as.home
                    ? 'Switch to this ADE’s engine'
                    : `Switch to ${phase.as.name}`}
                </Button>
              ) : (
                <Button type="submit" size="lg" disabled={checking}>
                  {checking
                    ? 'Connecting'
                    : phase.kind === 'failed'
                      ? 'Try again'
                      : 'Add and switch'}
                </Button>
              )}
            </DialogFooter>
          ) : null}
        </form>
      </FormDialogContent>
    </Dialog>
  )
}
