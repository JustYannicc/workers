/**
 * From T3 Code (apps/web/src/components/ui/toast.logic.ts at 72387102edd).
 * Copyright (c) 2026 T3 Tools Inc., MIT: see ade/NOTICE.
 *
 * Changed for iii: only the layout of the stack is taken over.
 */

export function shouldHideCollapsedToastContent(
  visibleToastIndex: number,
  visibleToastCount: number,
): boolean {
  if (visibleToastCount <= 1) return false
  return visibleToastIndex > 0
}

interface ToastWithLayoutProps {
  height?: number | null | undefined
  transitionStatus?: 'starting' | 'ending' | undefined
}

interface VisibleToastLayoutItem<TToast extends object> {
  toast: TToast
  visibleIndex: number
  offsetY: number
}

export function buildVisibleToastLayout<TToast extends object>(
  visibleToasts: readonly (TToast & ToastWithLayoutProps)[],
): {
  frontmostHeight: number
  items: VisibleToastLayoutItem<TToast & ToastWithLayoutProps>[]
} {
  let fullIndex = 0
  let fullOffsetY = 0
  let liveIndex = 0
  let liveOffsetY = 0

  const items = visibleToasts.map((toast) => {
    const height = normalizeToastHeight(toast.height)

    if (toast.transitionStatus === 'ending') {
      const item = { toast, visibleIndex: fullIndex, offsetY: fullOffsetY }
      fullOffsetY += height
      fullIndex += 1
      return item
    }

    const item = { toast, visibleIndex: liveIndex, offsetY: liveOffsetY }
    fullOffsetY += height
    fullIndex += 1
    liveOffsetY += height
    liveIndex += 1
    return item
  })

  const frontmostLiveToast = visibleToasts.find(
    (toast) => toast.transitionStatus !== 'ending',
  )
  return {
    frontmostHeight: normalizeToastHeight(frontmostLiveToast?.height),
    items,
  }
}

function normalizeToastHeight(height: number | null | undefined): number {
  return typeof height === 'number' && Number.isFinite(height) && height > 0
    ? height
    : 0
}
