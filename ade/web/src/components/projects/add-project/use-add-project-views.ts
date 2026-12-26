/**
 * The pages of the "Add project" screen, and moving between them.
 *
 * Taken from T3 Code (`OpenCommandPaletteDialog` in
 * apps/web/src/components/CommandPalette.tsx at 5a09406d4c,
 * https://github.com/pingdotgg/t3code), changed for iii.
 * Copyright (c) 2026 T3 Tools Inc. MIT License, see ade/NOTICE.
 *
 * iii: one engine, so no step for the machine. Back from the folder of a clone
 * leads to its address, and what was typed is still there.
 */
import { useEffect, useReducer, useRef, useState } from 'react'
import type { ChatProject } from '@/lib/backend/projects'
import type { ChatCapabilities } from '@/lib/chat-capabilities'
import { createBrowseNavigationCoordinator } from './filesystem'
import {
  type HostFolders,
  loadHostFolders,
  prefetchBrowsePath,
} from './folder-listing'
import {
  type AddProjectCloneFlow,
  type AddProjectRemoteSource,
  getAddProjectInitialQuery,
} from './operations'
import {
  type CommandPaletteView,
  reduceCommandPaletteSearchState,
} from './palette-logic'
import { getBrowseDirectoryPath } from './paths'
import { rememberTyped, typedBefore } from './typed-text'

/** What the screen needs from the console around it. */
export interface AddProjectHost {
  readonly projects: readonly ChatProject[]
  readonly capabilities: ChatCapabilities
  /** The IDE worker is there. */
  readonly canBrowse: boolean
  /** The Chat setting `projects_folder`. */
  readonly projectsFolder: string | null
  /** What `./` starts from: the folder of the chat on screen. */
  readonly currentProjectCwd: string | null
  /** Back from the first page. */
  readonly onExit: () => void
  readonly onClose: () => void
  /** A chat in it: the one it was picked for, else a new one. */
  readonly openProject: (project: ChatProject, folder: string) => void
  /** Its latest chat, else as above. */
  readonly openExistingProject: (project: ChatProject) => void
  /** On a harness without projects: a chat in the folder. */
  readonly openFolder: (folder: string) => Promise<void>
  /** Where a worker is set up. */
  readonly openWorkerSetup: (worker: string) => void
  /** Later: whether the person is still where they are now. */
  readonly captureProjectOpen: () => () => boolean
}

/** Another project here has the repository that is about to be cloned. */
export interface ExistingRepository {
  readonly projectId: string
  readonly projectName: string
}

/** Goes up with every screen: an answer for an older one opens nothing. */
let latestSession = 0

export function useAddProjectViews(host: AddProjectHost) {
  const latest = useRef(host)
  latest.current = host
  const [folders, setFolders] = useState<HostFolders | null>(null)
  useEffect(() => {
    let gone = false
    void loadHostFolders().then((loaded) => {
      if (!gone) setFolders(loaded)
    })
    return () => {
      gone = true
    }
  }, [])

  const sourcesView: CommandPaletteView = {
    step: 'sources',
  }
  const [searchState, dispatchSearch] = useReducer(
    reduceCommandPaletteSearchState,
    { query: '', views: [{ view: sourcesView, parentQuery: '' }] },
  )
  const { query, views: viewStack } = searchState
  const view = viewStack[viewStack.length - 1].view
  const { step } = view
  const viewGeneration = useRef(0)
  const [highlighted, setHighlighted] = useState<string | null>(null)
  const [browseGeneration, setBrowseGeneration] = useState(0)
  const [browseNavigation] = useState(createBrowseNavigationCoordinator)
  const [pendingBrowseItemValue, setPendingBrowseItemValue] = useState<
    string | null
  >(null)
  const [addProjectCloneFlow, setAddProjectCloneFlow] =
    useState<AddProjectCloneFlow | null>(null)
  const [existingRepository, setExistingRepository] =
    useState<ExistingRepository | null>(null)
  const [newProjectsRoot, setNewProjectsRoot] = useState<string | null>(null)
  const [isRemoteProjectLookingUp, setIsRemoteProjectLookingUp] =
    useState(false)
  const cloneLookupGeneration = useRef(0)

  const mounted = useRef(false)
  const session = useRef(0)
  useEffect(() => {
    mounted.current = true
    latestSession += 1
    session.current = latestSession
    return () => {
      mounted.current = false
      browseNavigation.invalidate()
      // A closed screen must not report its lookup that is under way.
      cloneLookupGeneration.current += 1
    }
  }, [browseNavigation])

  const projectsRoot = newProjectsRoot ?? host.projectsFolder ?? '~'
  const isRepositoryStep = addProjectCloneFlow?.step === 'repository'

  /** Under what the text of the page on screen is remembered. */
  const typedStep =
    step === 'clone' && addProjectCloneFlow
      ? addProjectCloneFlow.step === 'repository'
        ? `clone:${addProjectCloneFlow.source}`
        : `to:${addProjectCloneFlow.remoteUrl}`
      : step === 'local' || step === 'new'
        ? step
        : null

  /* ── moving between pages ── */

  const leaveView = () => {
    viewGeneration.current += 1
    browseNavigation.invalidate()
    setPendingBrowseItemValue(null)
    cloneLookupGeneration.current += 1
    setIsRemoteProjectLookingUp(false)
    setExistingRepository(null)
    setHighlighted(null)
  }

  const pushPaletteView = (next: CommandPaletteView, typed?: string): void => {
    leaveView()
    dispatchSearch({ type: 'push', view: next, query: typed })
  }

  const popView = (): void => {
    if (step === 'clone' && addProjectCloneFlow?.step === 'confirm') {
      const { source, repositoryInput } = addProjectCloneFlow
      leaveView()
      setAddProjectCloneFlow({ step: 'repository', source })
      dispatchSearch({ type: 'query', query: repositoryInput })
      setBrowseGeneration((generation) => generation + 1)
      return
    }
    leaveView()
    if (step === 'clone') setAddProjectCloneFlow(null)
    if (viewStack.length <= 1) latest.current.onExit()
    else dispatchSearch({ type: 'back' })
  }

  const setQuery = (next: string): void => {
    dispatchSearch({ type: 'query', query: next })
    if (typedStep) rememberTyped(typedStep, next, view.initialQuery)
  }

  function handleQueryChange(nextQuery: string): void {
    browseNavigation.invalidate()
    setPendingBrowseItemValue(null)
    setHighlighted(null)
    setExistingRepository(null)
    if (isRepositoryStep && nextQuery !== query) {
      cloneLookupGeneration.current += 1
      setIsRemoteProjectLookingUp(false)
    }
    setQuery(nextQuery)
    if (nextQuery === '' && view.initialQuery) popView()
  }

  const runBrowseNavigation = async (
    pendingItemValue: string | null,
    load: () => Promise<void>,
    commit: () => void,
  ): Promise<void> => {
    setPendingBrowseItemValue(pendingItemValue)
    await browseNavigation.run(load, () => {
      setPendingBrowseItemValue(null)
      commit()
    })
  }

  /** A folder field that starts at `base`, with its folders already there. */
  const startBrowse = async (
    nextStep: 'local' | 'folder',
    base: string | null,
    pendingItemValue: string,
  ): Promise<void> => {
    const known = await loadHostFolders()
    setFolders(known)
    let initialQuery = getAddProjectInitialQuery(base)
    // Nobody knows where `~` is here, so it starts at a folder that is known.
    if (known.home === null && initialQuery.startsWith('~') && known.roots[0]) {
      const root = known.roots.find((path) => path !== '/') ?? known.roots[0]
      initialQuery = getAddProjectInitialQuery(root)
    }
    const typed = nextStep === 'local' ? typedBefore('local') : undefined
    await runBrowseNavigation(
      pendingItemValue,
      () =>
        host.canBrowse
          ? prefetchBrowsePath(
              getBrowseDirectoryPath(typed ?? initialQuery),
              host.currentProjectCwd,
              known,
            )
          : Promise.resolve(),
      () =>
        pushPaletteView(
          {
            step: nextStep,
            initialQuery,
          },
          typed,
        ),
    )
  }

  const startAddProjectBrowse = (pendingItemValue: string): Promise<void> =>
    startBrowse('local', host.projectsFolder, pendingItemValue)

  /** iii: another folder than usual, for this new project only. */
  const startNewProjectFolder = (pendingItemValue: string): Promise<void> =>
    startBrowse('folder', projectsRoot, pendingItemValue)

  const startAddProjectClone = (source: AddProjectRemoteSource): void => {
    pushPaletteView({ step: 'clone' }, typedBefore(`clone:${source}`))
    setAddProjectCloneFlow({ step: 'repository', source })
  }

  const startNewProject = (): void => {
    setNewProjectsRoot(null)
    pushPaletteView({ step: 'new' }, typedBefore('new'))
  }

  /**
   * What is done with a project once it is there: this screen closes, unless
   * something else is on it by now, and its chat opens, unless the person has
   * gone somewhere else.
   */
  const captureOpen = (onOpen: () => void) => {
    const generation = viewGeneration.current
    const isCurrent = host.captureProjectOpen()
    const mine = session.current
    return (open: (host: AddProjectHost) => void) => {
      const closed = !mounted.current && latestSession === mine
      const isCurrentView =
        mounted.current && viewGeneration.current === generation
      if (!isCurrentView && !closed) return
      onOpen()
      if (!closed) latest.current.onClose()
      if (isCurrent()) open(latest.current)
    }
  }

  return {
    query,
    view,
    step,
    folders,
    highlighted,
    setHighlighted,
    /** A new one starts with nothing chosen and the caret at the end. */
    pageKey: `${viewStack.length}-${browseGeneration}-${step}-${addProjectCloneFlow?.step ?? 'none'}`,
    /** The field gets another text without being typed into. */
    advance: (nextQuery: string) => {
      setHighlighted(null)
      setQuery(nextQuery)
      setBrowseGeneration((generation) => generation + 1)
    },
    setQuery,
    handleQueryChange,
    leaveView,
    popView,
    /** The folder field of a clone, after its repository is known. */
    showDestination: (destination: string) => {
      dispatchSearch({ type: 'query', query: destination })
      setBrowseGeneration((generation) => generation + 1)
    },
    pendingBrowseItemValue,
    runBrowseNavigation,
    addProjectCloneFlow,
    setAddProjectCloneFlow,
    existingRepository,
    setExistingRepository,
    projectsRoot,
    setNewProjectsRoot,
    cloneLookupGeneration,
    isRemoteProjectLookingUp,
    setIsRemoteProjectLookingUp,
    captureOpen,
    startAddProjectBrowse,
    startNewProjectFolder,
    startAddProjectClone,
    startNewProject,
  }
}
