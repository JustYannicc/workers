import type { DiffOp } from './diff'

export interface GutterLine {
  line: number
  side: 'old' | 'new'
}

/** Pierre renders each gutter cell as `[data-line-type][data-column-number]`
    inside the diff's shadow root; the click reaches the host with the inner
    nodes on `composedPath()`. Deleted rows number the old file. */
export function gutterLineFromPath(path: readonly EventTarget[]): GutterLine | null {
  for (const target of path) {
    const dataset = (target as { dataset?: DOMStringMap }).dataset
    const raw = dataset?.columnNumber
    if (raw === undefined) continue
    const line = Number.parseInt(raw, 10)
    if (!Number.isFinite(line) || line < 1) return null
    return { line, side: dataset?.lineType === 'deletion' ? 'old' : 'new' }
  }
  return null
}

/** Whether a click in the gutter is for the console's plus, which starts a
    comment on the line, and not for the line number it sits in. A finger
    can't hover: its tap on a number is what brings the plus. A console
    without the plus has nothing there, and every click is for the number. */
export function isCommentClick(path: readonly EventTarget[], touch: boolean): boolean {
  return path.some((target) => {
    const part = target as Partial<HTMLElement>
    if (part.dataset?.gutterUtilitySlot !== undefined) return true
    return (
      touch &&
      part.dataset?.columnNumber !== undefined &&
      part.querySelector?.('[data-gutter-utility-slot]') != null
    )
  })
}

/** The working-file line that stands where an old-file line used to be:
    the line itself when it survived, else the first line after the last
    kept line before it. */
export function newLineForOld(ops: readonly DiffOp[], oldLine: number): number {
  let lastNew = 0
  for (const op of ops) {
    if (op.type === 'same') {
      if (op.oldLine >= oldLine) return op.newLine
      lastNew = op.newLine
    } else if (op.type === 'add') {
      lastNew = op.newLine
    } else if (op.oldLine >= oldLine) {
      return Math.max(1, lastNew + 1)
    }
  }
  return Math.max(1, lastNew + 1)
}

/** First changed line in the working file, or 1 for an unchanged body. */
export function firstChangedLine(ops: readonly DiffOp[]): number {
  for (const op of ops) {
    if (op.type === 'add') return op.newLine
    if (op.type === 'del') return newLineForOld(ops, op.oldLine)
  }
  return 1
}

export function resolveEditorLine(ops: readonly DiffOp[], target: GutterLine): number {
  return target.side === 'new' ? target.line : newLineForOld(ops, target.line)
}
