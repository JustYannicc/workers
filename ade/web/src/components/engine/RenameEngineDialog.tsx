import { useState } from 'react'
import { Button } from '@/components/shadcn/button'
import { Dialog, DialogClose, DialogFooter } from '@/components/shadcn/dialog'
import { Input } from '@/components/shadcn/input'
import {
  FormDialogContent,
  FormDialogDescription,
  FormDialogTitle,
} from '@/components/ui/FormDialog'
import {
  changeEngine,
  ENGINE_NAME_MAX,
  type EngineChoice,
  NOT_SAVED,
} from '@/lib/engines'
import { EngineField } from './EngineField'

/*
 * After T3 Code's `RenameEnvironmentDialog`
 * (`apps/web/src/components/settings/RenameEnvironmentDialog.tsx`). There the
 * machine keeps its name; an engine has none, so this browser does.
 * Copyright (c) 2026 T3 Tools Inc. MIT License, see `ade/NOTICE`.
 */

/** Unmounts when closed, so each opening starts from the current name. */
function RenameForm({
  engine,
  onClose,
}: {
  engine: EngineChoice
  onClose: () => void
}) {
  const [name, setName] = useState(engine.name)
  const [refused, setRefused] = useState(false)
  return (
    <form
      onSubmit={(event) => {
        event.preventDefault()
        if (name.trim() === engine.name) return
        if (changeEngine(engine.id, { name })) onClose()
        else setRefused(true)
      }}
    >
      <div className="flex flex-col gap-4 p-5">
        <div className="flex flex-col gap-1 pr-8">
          <FormDialogTitle>Rename engine</FormDialogTitle>
          <FormDialogDescription>
            The name shows in this browser only.
          </FormDialogDescription>
        </div>
        <EngineField
          id="engine-rename"
          label="Name"
          hint={
            engine.home
              ? 'Leave empty to call it this ADE’s engine.'
              : 'Leave empty to name it after the address.'
          }
        >
          <Input
            id="engine-rename"
            autoComplete="off"
            maxLength={ENGINE_NAME_MAX}
            value={name}
            aria-describedby="engine-rename-hint"
            onChange={(event) => setName(event.target.value)}
          />
        </EngineField>
        {refused ? (
          <p role="alert" className="text-sm text-destructive-ink">
            {NOT_SAVED}
          </p>
        ) : null}
      </div>
      <DialogFooter className="m-0">
        <DialogClose render={<Button type="button" variant="secondary" />}>
          Cancel
        </DialogClose>
        <Button type="submit" disabled={name.trim() === engine.name}>
          Save
        </Button>
      </DialogFooter>
    </form>
  )
}

export function RenameEngineDialog({
  engine,
  onClose,
}: {
  engine: EngineChoice | null
  onClose: () => void
}) {
  return (
    <Dialog
      open={engine !== null}
      onOpenChange={(open) => {
        if (!open) onClose()
      }}
    >
      <FormDialogContent className="w-[min(26rem,calc(100vw-2rem))] [--dialog-max-width:26rem]">
        {engine ? (
          <RenameForm key={engine.id} engine={engine} onClose={onClose} />
        ) : null}
      </FormDialogContent>
    </Dialog>
  )
}
