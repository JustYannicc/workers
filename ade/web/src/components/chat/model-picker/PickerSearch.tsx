import { Search } from '@iii-workers/icons'
import type { KeyboardEvent, RefObject } from 'react'

/** The search over every harness's models; it has the caret while rows are walked. */
export function PickerSearch({
  inputRef,
  value,
  onChange,
  onKeyDown,
  activeId,
  autoFocus,
}: {
  inputRef: RefObject<HTMLInputElement | null>
  value: string
  onChange: (next: string) => void
  onKeyDown: (event: KeyboardEvent<HTMLInputElement>) => void
  /** The row the arrows are on. */
  activeId: string | undefined
  autoFocus: boolean
}) {
  return (
    <div className="flex h-11 shrink-0 items-center gap-2 border-b border-edge px-3">
      <Search aria-hidden className="size-4 shrink-0 text-ink-faint" />
      <input
        ref={inputRef}
        type="search"
        value={value}
        onChange={(event) => onChange(event.target.value)}
        onKeyDown={onKeyDown}
        // biome-ignore lint/a11y/noAutofocus: the menu opened to pick a model; typing is the fastest way to one
        autoFocus={autoFocus}
        placeholder="Search all models"
        aria-label="filter models"
        role="combobox"
        aria-expanded="true"
        aria-controls="model-picker-list"
        aria-activedescendant={activeId}
        autoCapitalize="none"
        autoCorrect="off"
        autoComplete="off"
        spellCheck={false}
        className="h-9 min-w-0 flex-1 bg-transparent text-ink outline-none placeholder:text-ink-faint [&::-webkit-search-cancel-button]:hidden"
      />
    </div>
  )
}
