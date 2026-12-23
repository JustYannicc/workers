// Copyright (c) 2026 T3 Tools Inc. MIT License, see ade/THIRD_PARTY_NOTICES.md.
// Changed for ADE.

interface TaskLinePrefix {
  indent: string
  /** The `x` or `X` it is ticked with. */
  tick: string
  checked: boolean
  markerSpace: string
  contentSpace: string
}

function parseTaskPrefix(
  head: string,
): { prefix: TaskLinePrefix; markerLength: number } | null {
  const match = head.match(/^([ \t]*)-([ \t]+)\[([ xX])\]([ \t]*)/)
  if (!match) return null
  const after = head.slice(match[0].length)
  if (after.length > 0 && !match[4]) return null
  return {
    prefix: {
      indent: match[1] ?? '',
      tick: match[3] === 'X' ? 'X' : 'x',
      checked: match[3] !== ' ',
      markerSpace: match[2]!,
      contentSpace: match[4]!,
    },
    markerLength: match[0].length,
  }
}

export function parseOpeningFence(
  line: string,
): { fence: string; language: string } | null {
  // The fences the classic composer reads too. Anything else (`~~~`, an info
  // string with more than a language) is prose in both, or an unclosed one
  // would swallow the lines after it.
  const match = /^(`{3,})([ \t]*[\w+#.-]*[ \t]*\r?)$/.exec(line)
  if (!match) return null
  return { fence: match[1]!, language: match[2]! }
}

export function isClosingFence(line: string, fence: string): boolean {
  const match = /^(`{3,}|~{3,})[ \t]*\r?$/.exec(line)
  if (!match) return false
  const run = match[1]!
  return run[0] === fence[0] && run.length >= fence.length
}

export type ListLinePrefix =
  | ({ kind: 'task' } & TaskLinePrefix)
  | {
      kind: 'bullet' | 'ordered'
      indent: string
      marker: string
      space: string
    }

export function parseListPrefix(
  line: string,
): { prefix: ListLinePrefix; markerLength: number } | null {
  const task = parseTaskPrefix(line)
  if (task)
    return {
      prefix: { kind: 'task', ...task.prefix },
      markerLength: task.markerLength,
    }
  const ordered = /^([ \t]*)(\d{1,9}[.)])((?:[ \t]+)|$)/.exec(line)
  if (ordered) {
    return {
      prefix: {
        kind: 'ordered',
        indent: ordered[1]!,
        marker: ordered[2]!,
        space: ordered[3]!,
      },
      markerLength: ordered[0].length,
    }
  }
  const bullet = /^([ \t]*)([-*+])((?:[ \t]+)|$)/.exec(line)
  if (bullet) {
    return {
      prefix: {
        kind: 'bullet',
        indent: bullet[1]!,
        marker: bullet[2]!,
        space: bullet[3]!,
      },
      markerLength: bullet[0].length,
    }
  }
  return null
}

export function listKey(prefix: ListLinePrefix): string {
  if (prefix.kind === 'task') return 'task'
  if (prefix.kind === 'ordered') return `ordered:${prefix.marker.slice(-1)}`
  return `bullet:${prefix.marker}`
}

export const LIST_NODE_NAMES = new Set([
  'taskList',
  'bulletList',
  'orderedList',
])

export const LIST_ITEM_NODE_NAMES = new Set(['taskItem', 'listItem'])
