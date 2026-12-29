import {
  createContext,
  useCallback,
  useContext,
  useLayoutEffect,
  useMemo,
  useState,
} from 'react'
import type { ComposerControlRegistration } from '@/types/injectable-ui'

/** A worker's control that only follows its default, by its `label`. */
export interface QuietControl {
  id: string
  label: string
}

interface QuietControls {
  /** The controls the menu lists instead of the toolbar. */
  list: readonly QuietControl[]
  report: (id: string, label: string | null) => void
  /** The person chose or used it: it stays in the toolbar of this chat. */
  keep: (id: string) => void
}

/** Provided by a composer whose menu can list them; without it all stay in view. */
export const QuietControlsContext = createContext<QuietControls | null>(null)

const NONE: ReadonlySet<string> = new Set()

/** `hasMenu`: without one there is nowhere else to list them. */
export function useQuietControls(
  chatId: string,
  hasMenu: boolean,
): QuietControls {
  const [atDefault, setAtDefault] = useState<ReadonlyMap<string, string>>(
    new Map(),
  )
  const [kept, setKept] = useState({ chatId, ids: NONE })
  const ids = kept.chatId === chatId ? kept.ids : NONE
  const report = useCallback((id: string, label: string | null) => {
    setAtDefault((current) => {
      if ((current.get(id) ?? null) === label) return current
      const next = new Map(current)
      if (label === null) next.delete(id)
      else next.set(id, label)
      return next
    })
  }, [])
  const keep = useCallback(
    (id: string) =>
      setKept((current) => {
        const before = current.chatId === chatId ? current.ids : NONE
        return before.has(id)
          ? current
          : { chatId, ids: new Set([...before, id]) }
      }),
    [chatId],
  )
  return useMemo(
    () => ({
      list: hasMenu
        ? [...atDefault].flatMap(([id, label]) =>
            ids.has(id) ? [] : [{ id, label }],
          )
        : [],
      report,
      keep,
    }),
    [hasMenu, atDefault, ids, report, keep],
  )
}

/** One control's place in the toolbar; null where every control stays in view. */
export function useQuietControl({
  id,
  label,
  render,
}: Pick<ComposerControlRegistration, 'id' | 'label' | 'render'>) {
  const quiet = useContext(QuietControlsContext)
  const report = quiet?.report
  const reportAtDefault = useMemo(
    // Without a name the menu could not list it.
    () =>
      report && label
        ? (atDefault: boolean) => report(id, atDefault ? label : null)
        : undefined,
    [report, id, label],
  )
  // What another version of the control said doesn't count for this one.
  // biome-ignore lint/correctness/useExhaustiveDependencies: render and label say which control it is
  useLayoutEffect(() => () => report?.(id, null), [report, id, label, render])
  if (!quiet) return null
  return {
    reportAtDefault,
    hidden: quiet.list.some((control) => control.id === id),
    keep: () => quiet.keep(id),
  }
}

/** Shows what the menu's row stands for: its own menu, or the focus on it. */
export function openQuietControl(within: HTMLElement | null, id: string) {
  const trigger = within?.querySelector<HTMLElement>(
    `[data-composer-control="${CSS.escape(id)}"] :is(button, input, select, a[href])`,
  )
  trigger?.focus()
  // Only what opens something: a press on anything else could change it.
  if (trigger?.matches('[aria-haspopup]')) trigger.click()
}
