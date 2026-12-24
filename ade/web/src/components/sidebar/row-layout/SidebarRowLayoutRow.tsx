/**
 * From T3 Code (apps/web/src/components/settings/SidebarRowLayoutRow.tsx at
 * 72387102edd). Copyright (c) 2026 T3 Tools Inc., MIT: see ade/NOTICE.
 *
 * Changed for iii: its own settings row, dialog and buttons, and the caller
 * draws the preview's rows.
 */
import { useRef } from 'react'
import { Button } from '@/components/shadcn/button'
import {
  Dialog,
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  DialogTrigger,
} from '@/components/shadcn/dialog'
import { SettingsRow } from '@/components/ui/Settings'
import type { SidebarPointerSensor } from '@/lib/sidebar-pointer-sensor'
import {
  DEFAULT_SIDEBAR_ROW_LAYOUT,
  isDefaultSidebarRowLayout,
} from '@/lib/sidebar-row-layout'
import {
  saveSidebarRowLayout,
  useSidebarRowLayout,
} from '@/lib/sidebar-row-layout-store'
import type { RenderRow } from './RowLayoutPreview'
import { SidebarRowLayoutEditor } from './SidebarRowLayoutEditor'

const reset = () => saveSidebarRowLayout(DEFAULT_SIDEBAR_ROW_LAYOUT)

/** Settings › Appearance: what a chat's row in the sidebar shows, and where. */
export function SidebarRowLayoutRow({
  id,
  renderRow,
}: {
  /** The row's anchor, for settings search. */
  id?: string
  /** Draws a sample chat with the sidebar's own row. */
  renderRow: RenderRow
}) {
  const isDefault = isDefaultSidebarRowLayout(useSidebarRowLayout())
  const doneRef = useRef<HTMLButtonElement>(null)
  const sensorRef = useRef<SidebarPointerSensor | null>(null)
  return (
    <SettingsRow
      id={id}
      label="Chat rows"
      description="Choose what each chat in the sidebar shows, and where."
      control={
        <Dialog
          onOpenChange={(open) => {
            // The editor stays mounted during the exit transition.
            if (!open) sensorRef.current?.cancel()
          }}
        >
          <DialogTrigger render={<Button variant="outline" size="sm" />}>
            Customize
          </DialogTrigger>
          <DialogContent className="max-h-[calc(100dvh-2rem)] overflow-y-auto sm:max-w-3xl">
            <DialogHeader>
              <DialogTitle>Chat rows</DialogTitle>
              <DialogDescription>
                Choose what each chat in the sidebar shows, and where.
              </DialogDescription>
            </DialogHeader>
            <SidebarRowLayoutEditor
              sensorRef={sensorRef}
              renderRow={renderRow}
            />
            <DialogFooter>
              <Button
                variant="ghost"
                disabled={isDefault}
                onClick={() => {
                  reset()
                  // Reset disables itself, which would drop focus out of the dialog.
                  doneRef.current?.focus()
                }}
              >
                Reset
              </Button>
              <DialogClose render={<Button ref={doneRef} />}>Done</DialogClose>
            </DialogFooter>
          </DialogContent>
        </Dialog>
      }
      action={
        isDefault ? null : (
          <Button
            variant="quiet"
            size="sm"
            aria-label="Reset chat rows to default"
            onClick={reset}
          >
            Reset
          </Button>
        )
      }
    />
  )
}
