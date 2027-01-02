import { Button } from '@/components/shadcn/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogTitle,
} from '@/components/shadcn/dialog'
import { lateCode } from '@/lib/late-code'
import type { ConfigurationOverlayProps } from '@/pages/Configuration/Overlay'

/** A file of its own: a chat can be shown without it. */
const settingsCode = lateCode(() => import('@/pages/Configuration/Overlay'))

/**
 * Settings open once their code is here: the dialog places the focus as it
 * opens, and an empty one over the whole window would look broken.
 */
export function LateSettings(props: ConfigurationOverlayProps) {
  const { module, failed, retry } = settingsCode.useCode()
  if (module) return <module.ConfigurationOverlay {...props} />
  if (!failed) return null
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) props.onClose()
      }}
    >
      <DialogContent role="alertdialog" showCloseButton={false}>
        <DialogTitle>Settings could not be loaded</DialogTitle>
        <DialogDescription>
          Check that the ADE is running, then try again.
        </DialogDescription>
        <DialogFooter>
          <Button variant="secondary" onClick={props.onClose}>
            Close
          </Button>
          <Button onClick={retry}>Try again</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
