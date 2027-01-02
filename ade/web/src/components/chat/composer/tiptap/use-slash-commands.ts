import { useEffect } from 'react'
import type { SlashCommand } from '@/lib/slash-commands'
import { useSlashEntries } from '@/lib/slash-lists'

/** Both editors offer the same page, harness, worker and skill commands. */
export function useSlashCommands(
  open: boolean,
  harness: string | null,
  compact: boolean,
  page: readonly SlashCommand[] | undefined,
  leads: boolean,
) {
  const { entries, note, refresh } = useSlashEntries({
    harness: harness ?? undefined,
    compact,
    page,
    leads,
  })
  useEffect(() => {
    if (open) refresh()
  }, [open, refresh])
  return { entries, note }
}
