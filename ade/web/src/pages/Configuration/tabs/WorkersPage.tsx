import { ChevronRight } from '@iii-workers/icons'
import { Pressable } from '@/components/ui/Pressable'
import { Skeleton } from '@/components/ui/Skeleton'
import {
  SettingsList,
  SettingsPageBody,
  SettingsPageHeader,
  SettingsSection,
} from '../components/primitives'
import type { SettingsNavEntry } from '../components/SettingsNavigation'

/**
 * Settings › Workers: every worker with settings that has no page of its own
 * in the sidebar, one row each. The row opens the worker's own form.
 */
export function WorkersPage({
  entries,
  isLoading,
  errorMessage,
  onOpen,
  onBack,
}: {
  entries: SettingsNavEntry[]
  isLoading: boolean
  errorMessage?: string
  onOpen: (configurationId: string) => void
  onBack?: () => void
}) {
  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-y-auto overscroll-contain">
      <SettingsPageHeader title="Workers" onBack={onBack} />
      <SettingsPageBody>
        <SettingsSection title="Workers" page="workers">
          {errorMessage ? (
            <p className="px-3 text-sm text-destructive sm:px-4" role="alert">
              {errorMessage}
            </p>
          ) : null}
          {!isLoading && !errorMessage && entries.length === 0 ? (
            <p className="px-3 text-sm text-muted-foreground sm:px-4">
              No other worker settings are registered.
            </p>
          ) : null}
          <SettingsList hidden={!isLoading && entries.length === 0}>
            {isLoading
              ? ['a', 'b', 'c', 'd'].map((key) => (
                  <li key={key} className="px-3 py-3 sm:px-4">
                    <Skeleton className="h-9 w-full" />
                  </li>
                ))
              : entries.map(
                  ({ id, icon: Icon, label, technicalName, description }) => (
                    <li
                      key={id}
                      className="first:*:rounded-t-xl last:*:rounded-b-xl"
                    >
                      <Pressable
                        onClick={() => onOpen(id)}
                        className="flex w-full items-center gap-3 px-3 py-3 text-left hover:bg-surface-hover sm:px-4"
                      >
                        <Icon
                          className="size-4 shrink-0 text-muted-foreground"
                          aria-hidden
                        />
                        <span className="min-w-0 flex-1">
                          <span className="block truncate text-sm font-medium text-foreground">
                            {label}
                          </span>
                          {(technicalName ?? description) ? (
                            <span className="mt-0.5 line-clamp-1 text-xs leading-normal text-muted-foreground">
                              {technicalName ?? description}
                            </span>
                          ) : null}
                        </span>
                        <ChevronRight
                          className="size-4 shrink-0 text-muted-foreground/60"
                          aria-hidden
                        />
                      </Pressable>
                    </li>
                  ),
                )}
          </SettingsList>
        </SettingsSection>
      </SettingsPageBody>
    </div>
  )
}
