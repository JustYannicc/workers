import {
  FolderInput,
  FolderPlus,
  Pencil,
  Pin,
  PinOff,
  Trash2,
} from '@iii-workers/icons'
import type { ReactNode } from 'react'
import { ProjectIcon } from '@/components/projects/ProjectIcon'
import {
  DropdownMenuRadioGroup,
  DropdownMenuSeparator,
  DropdownMenuShortcut,
  DropdownMenuSub,
} from '@/components/shadcn/dropdown-menu'
import {
  ChatMenuItem,
  ChatMenuRadioItem,
  ChatMenuSubContent,
  ChatMenuSubTrigger,
} from '@/components/ui/ChatMenu'
import { type ChatProject, NO_PROJECT } from '@/lib/backend/projects'
import { type ArrangeActions, ArrangeMenuItems } from './ArrangeMenu'

import { ARCHIVE_KEY, keyLabel, PIN_KEY } from './use-list-commands'

interface ConversationMenuItemsProps {
  keys?: boolean
  /** The project the chat is in; absent or `none`: No project. */
  projectId?: string
  onOpenDetails: () => void
  /** The projects of "Move to project", which needs `onMoveToProject` too. */
  projects?: readonly ChatProject[]
  onMoveToProject?: (projectId: string) => Promise<void> | void
  /** Make a project of its folder; absent where that can't be. */
  onTurnIntoProject?: () => void
  pinned?: boolean
  onTogglePin?: () => void
  afterPin?: ReactNode
  move?: ArrangeActions['move']
  archived?: boolean
  onToggleArchive?: () => void
  archivedWith?: string
  afterArrange?: ReactNode
  /** Above Delete, below the line. */
  beforeRemove?: ReactNode
  /** Absent: the menu has no Delete. */
  onRemove?: () => void
  /** What only this place adds, after the details. */
  children?: ReactNode
}

/** What a chat's menu offers, in its row of the list and in its header. */
export function ConversationMenuItems({
  keys = false,
  projectId = NO_PROJECT,
  onOpenDetails,
  projects,
  onMoveToProject,
  onTurnIntoProject,
  pinned,
  onTogglePin,
  afterPin,
  move,
  archived,
  onToggleArchive,
  archivedWith,
  afterArrange,
  beforeRemove,
  onRemove,
  children,
}: ConversationMenuItemsProps) {
  const PinIcon = pinned ? PinOff : Pin
  return (
    <>
      <ChatMenuItem onClick={onOpenDetails}>
        <Pencil aria-hidden />
        Conversation details
      </ChatMenuItem>
      {children}
      {projects && onMoveToProject ? (
        <DropdownMenuSub>
          <ChatMenuSubTrigger>
            <FolderInput aria-hidden />
            Move to project
          </ChatMenuSubTrigger>
          <ChatMenuSubContent data-row-menu="" className="min-w-48">
            <DropdownMenuRadioGroup
              value={projectId}
              onValueChange={(value) => {
                if (typeof value !== 'string') return
                if (value !== projectId) {
                  void Promise.resolve(onMoveToProject(value)).catch(
                    () => undefined,
                  )
                }
              }}
            >
              {projects.map((project) => (
                <ChatMenuRadioItem
                  key={project.id}
                  value={project.id}
                  // Typing finds it by its name, not by the letters
                  // of its icon.
                  label={project.name}
                >
                  <ProjectIcon project={project} />
                  <span className="truncate">{project.name}</span>
                </ChatMenuRadioItem>
              ))}
              <ChatMenuRadioItem value={NO_PROJECT}>
                No project
              </ChatMenuRadioItem>
            </DropdownMenuRadioGroup>
          </ChatMenuSubContent>
        </DropdownMenuSub>
      ) : null}
      {onTurnIntoProject ? (
        <ChatMenuItem onClick={onTurnIntoProject}>
          <FolderPlus aria-hidden />
          Turn into project
        </ChatMenuItem>
      ) : null}
      {pinned !== undefined ? (
        <ChatMenuItem disabled={!onTogglePin} onClick={() => onTogglePin?.()}>
          <PinIcon aria-hidden />
          {pinned ? 'Unpin' : 'Pin'}
          {keys && onTogglePin ? (
            <DropdownMenuShortcut>{keyLabel(PIN_KEY)}</DropdownMenuShortcut>
          ) : null}
        </ChatMenuItem>
      ) : null}
      {afterPin}
      <ArrangeMenuItems
        move={move}
        archived={archived}
        onToggleArchive={onToggleArchive}
        archivedWith={archivedWith}
        shortcut={keys ? keyLabel(ARCHIVE_KEY) : undefined}
      />
      {afterArrange}
      {onRemove ? (
        <>
          <DropdownMenuSeparator className="my-1.5" />
          {beforeRemove}
          <ChatMenuItem variant="destructive" onClick={onRemove}>
            <Trash2 aria-hidden />
            Delete
          </ChatMenuItem>
        </>
      ) : null}
    </>
  )
}
