/**
 * The "Add project" screen: where a project comes from, then the repository,
 * then its folder. This is what happens when one is submitted; the pages are
 * in `use-add-project-views.ts`, their rows in `add-project-groups.tsx`.
 *
 * Taken from T3 Code (`OpenCommandPaletteDialog` in
 * apps/web/src/components/CommandPalette.tsx at 5a09406d4c,
 * https://github.com/pingdotgg/t3code), changed for iii.
 * Copyright (c) 2026 T3 Tools Inc. MIT License, see ade/NOTICE.
 */
import { useRef, useState } from 'react'
import { stackedToast, toastManager } from '@/components/ui/Toast'
import { applyProject, refreshChatProjects } from '@/hooks/use-chat-projects'
import {
  attemptKey,
  cloneProject,
  projectErrorMessage,
  settleAttempt,
} from '@/lib/backend/project-clones'
import { parseProjectError } from '@/lib/backend/projects'
import { type RepositoryInfo, viewRepository } from '@/lib/backend/repositories'
import { holdProjectCloneToasts } from '@/lib/project-clones'
import { addFolderProject, readyFolder } from './add-folder-project'
import {
  getCloneDirectoryName,
  normalizePastedCloneUrl,
  withoutPastedLogin,
} from './clone-url'
import { hostPath, NO_FOLDERS } from './folder-listing'
import { createNamedProject } from './new-project'
import {
  type AddProjectRemoteSource,
  getAddProjectInitialQuery,
  getCloneDestinationPath,
  githubIncompleteOwnerRepositoryMessage,
} from './operations'
import {
  findProjectByPath,
  getBrowseParentPath,
  isExplicitRelativeProjectPath,
  isUnsupportedWindowsProjectPath,
  normalizeProjectPathForDispatch,
} from './paths'
import { forgetTyped, rememberTyped, typedBefore } from './typed-text'
import {
  type AddProjectHost,
  useAddProjectViews,
} from './use-add-project-views'

function reportError(title: string, description: string): void {
  toastManager.add(stackedToast({ type: 'error', title, description }))
}

export function useAddProject(host: AddProjectHost) {
  const views = useAddProjectViews(host)
  const {
    query,
    step,
    folders,
    leaveView,
    popView,
    showDestination,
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
  } = views
  const [olderFilesLater, setOlderFilesLater] = useState(false)
  // State lags a render behind, so a repeated Enter could start a second one.
  const submitting = useRef(false)
  const [isSubmitting, setIsSubmitting] = useState(false)

  /* ── a project ── */

  /** One at a time, whatever is pressed. */
  const submit = async (run: () => Promise<void>): Promise<void> => {
    if (submitting.current) return
    submitting.current = true
    setIsSubmitting(true)
    try {
      await run()
    } finally {
      submitting.current = false
      setIsSubmitting(false)
    }
  }

  /** The whole path of what was typed, or why it can't be one. */
  const resolveTypedPath = (raw: string, title: string): string | null => {
    const known = folders ?? NO_FOLDERS
    const typed = raw.trim()
    if (typed.length === 0) return null
    if (isUnsupportedWindowsProjectPath(typed, known.platform)) {
      reportError(title, 'Windows-style paths are only supported on Windows.')
      return null
    }
    if (isExplicitRelativeProjectPath(typed) && !host.currentProjectCwd) {
      reportError(title, 'Relative paths require an active project.')
      return null
    }
    // Without a known home folder the harness writes `~` out itself.
    return hostPath(typed, host.currentProjectCwd, known) ?? typed
  }

  const submitBrowseFolder = (rawCwd: string): Promise<void> =>
    submit(async () => {
      const cwd = resolveTypedPath(rawCwd, 'Failed to add project')
      if (cwd === null) return
      if (step === 'folder') {
        setNewProjectsRoot(cwd)
        popView()
        return
      }
      const open = captureOpen(forgetTyped)
      const existing = findProjectByPath(host.projects, cwd)
      if (existing) {
        open((to) => to.openExistingProject(existing))
        return
      }
      try {
        if (!host.capabilities.projects) {
          const folder = await readyFolder(cwd)
          await host.openFolder(folder)
          open(() => undefined)
          return
        }
        const added = await addFolderProject(cwd, host.canBrowse)
        open((to) =>
          added.kind === 'existing'
            ? to.openExistingProject(added.project)
            : to.openProject(added.project, added.folder),
        )
      } catch (error) {
        reportError('Failed to add project', projectErrorMessage(error))
      }
    })

  const newProjectName = query.trim()
  const submitNewProject = (): Promise<void> =>
    submit(async () => {
      if (step !== 'new' || newProjectName.length === 0) return
      const open = captureOpen(forgetTyped)
      const folder = resolveTypedPath(
        projectsRoot,
        'Could not create the project',
      )
      if (folder === null) return
      await createNamedProject({ name: newProjectName, folder }, (project) =>
        open((to) => to.openProject(project, project.folders[0] ?? '')),
      )
    })

  /* ── a clone ── */

  const confirmRepository = (
    source: AddProjectRemoteSource,
    repositoryInput: string,
    repository: RepositoryInfo | null,
    remoteUrl: string,
    loginRemoved: boolean,
  ): void => {
    leaveView()
    const typed = typedBefore(`to:${remoteUrl}`)
    // Kept without a login that was in it.
    rememberTyped(`clone:${source}`, repositoryInput)
    setOlderFilesLater(false)
    setAddProjectCloneFlow({
      step: 'confirm',
      source,
      repositoryInput,
      repository,
      remoteUrl,
      loginRemoved,
    })
    showDestination(
      typed ??
        getCloneDestinationPath(
          getAddProjectInitialQuery(host.projectsFolder),
          getCloneDirectoryName(repository?.nameWithOwner ?? remoteUrl),
        ),
    )
  }

  /** iii: one out of the list; it needs no looking up. */
  const chooseRepository = (repository: RepositoryInfo): void => {
    if (!addProjectCloneFlow) return
    confirmRepository(
      addProjectCloneFlow.source,
      repository.nameWithOwner,
      repository,
      repository.url,
      false,
    )
  }

  const submitRepository = async (): Promise<void> => {
    if (addProjectCloneFlow?.step !== 'repository') return
    const { source } = addProjectCloneFlow
    const rawRepository = query.trim()
    if (rawRepository.length === 0 || isRemoteProjectLookingUp) return

    const incompleteOwnerMessage = githubIncompleteOwnerRepositoryMessage(
      source,
      rawRepository,
    )
    if (incompleteOwnerMessage) {
      reportError('Repository name incomplete', incompleteOwnerMessage)
      return
    }
    const cleaned = withoutPastedLogin(rawRepository)
    if (cleaned === null) {
      reportError(
        'Clone failed',
        'There is an “@” in this address where only a login has one. Paste it without the login.',
      )
      return
    }
    if (source === 'url') {
      const remoteUrl = normalizePastedCloneUrl(cleaned.url)
      confirmRepository(
        source,
        cleaned.url,
        null,
        remoteUrl,
        cleaned.loginRemoved,
      )
      return
    }

    setIsRemoteProjectLookingUp(true)
    const lookupGeneration = ++cloneLookupGeneration.current
    try {
      const repository = await viewRepository(source, cleaned.url)
      if (lookupGeneration !== cloneLookupGeneration.current) return
      setIsRemoteProjectLookingUp(false)
      confirmRepository(
        source,
        cleaned.url,
        repository,
        repository.url,
        cleaned.loginRemoved,
      )
    } catch (error) {
      if (lookupGeneration !== cloneLookupGeneration.current) return
      setIsRemoteProjectLookingUp(false)
      reportError('Repository lookup failed', projectErrorMessage(error))
    }
  }

  const submitClone = (
    destinationPathInput: string,
    /** Its folder's parent isn't there; cloning creates it. */
    parentMissing: boolean,
    secondCopy = false,
  ): Promise<void> =>
    submit(async () => {
      if (addProjectCloneFlow?.step !== 'confirm') return
      const path = resolveTypedPath(destinationPathInput, 'Clone failed')
      if (path === null) return
      const open = captureOpen(forgetTyped)
      const attempt = {
        url: addProjectCloneFlow.remoteUrl,
        path,
        ...(olderFilesLater ? { older_files_later: true } : {}),
        ...(secondCopy ? { second_copy: true } : {}),
      }
      // The harness tells of the project before this call has its answer.
      const release = holdProjectCloneToasts()
      try {
        const parent = getBrowseParentPath(path)
        if (parentMissing && parent)
          await readyFolder(normalizeProjectPathForDispatch(parent))
        const project = await cloneProject({
          ...attempt,
          key: attemptKey(attempt),
        })
        settleAttempt(attempt)
        applyProject(project)
        void refreshChatProjects()
        open((to) => to.openProject(project, project.folders[0] ?? path))
      } catch (error) {
        settleAttempt(attempt, error)
        const refused = parseProjectError(error)
        if (refused?.code === 'repository_exists' && refused.project_id) {
          setExistingRepository({
            projectId: refused.project_id,
            projectName: refused.project_name ?? '',
          })
          return
        }
        const holder =
          refused?.code === 'folder_taken'
            ? host.projects.find(({ id }) => id === refused.project_id)
            : undefined
        if (holder) open((to) => to.openExistingProject(holder))
        else reportError('Clone failed', projectErrorMessage(error))
      } finally {
        release()
      }
    })

  const openRepositoryProject = (): void => {
    const project = host.projects.find(
      ({ id }) => id === existingRepository?.projectId,
    )
    if (project)
      captureOpen(forgetTyped)((to) => to.openExistingProject(project))
  }

  return {
    ...views,
    olderFilesLater,
    setOlderFilesLater,
    newProjectName,
    isSubmitting,
    chooseRepository,
    submitBrowseFolder,
    submitNewProject,
    submitRepository,
    submitClone,
    openRepositoryProject,
  }
}

export type AddProject = ReturnType<typeof useAddProject>
