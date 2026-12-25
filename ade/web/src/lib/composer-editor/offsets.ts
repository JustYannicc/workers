// Copyright (c) 2026 T3 Tools Inc. MIT License, see ade/NOTICE.
// Changed for ADE.

import type { RichDocMap, RichRun } from './doc-runs'

// Run ends belong to the next run, except code ends must stay inside their closing fence.
function runOwnsOffset(run: RichRun, flatOffset: number): boolean {
  const end = run.flatStart + run.docLen
  return (
    flatOffset < end || (flatOffset === end && run.nodeName === 'codeBlock')
  )
}

export function flatToMarkdown(map: RichDocMap, flatOffset: number): number {
  const bounded = Math.max(0, Math.min(flatOffset, map.docLength))
  for (const run of map.runs) {
    if (runOwnsOffset(run, bounded)) {
      if (run.kind === 'text' || run.kind === 'token') {
        return run.mdStart + run.openLen + (bounded - run.flatStart)
      }
      return run.mdStart + (bounded - run.flatStart)
    }
  }
  const last = map.runs[map.runs.length - 1]
  return last ? last.mdStart + last.mdLen : 0
}

export function markdownToFlat(
  map: RichDocMap,
  markdownOffset: number,
): number {
  for (const run of map.runs) {
    if (markdownOffset < run.mdStart + run.mdLen) {
      if (run.kind === 'prefix') return run.flatStart
      if (run.kind === 'text' || run.kind === 'token') {
        const within = markdownOffset - run.mdStart
        if (within <= run.openLen) return run.flatStart
        // A chip is one document position however long its source is.
        if (run.kind === 'token' || within >= run.openLen + run.docLen) {
          return run.flatStart + run.docLen
        }
        return run.flatStart + (within - run.openLen)
      }
      return run.flatStart + Math.min(markdownOffset - run.mdStart, run.docLen)
    }
  }
  return map.docLength
}

export function flatToPm(map: RichDocMap, flatOffset: number): number {
  const bounded = Math.max(0, Math.min(flatOffset, map.docLength))
  for (const run of map.runs) {
    if (bounded < run.flatStart + run.docLen) {
      return run.pmPos + (bounded - run.flatStart)
    }
  }
  const last = map.runs[map.runs.length - 1]
  if (!last) return 1
  return last.pmPos + last.docLen
}

export function pmToFlat(map: RichDocMap, pmPos: number): number {
  for (const run of map.runs) {
    if (pmPos >= run.pmPos && pmPos <= run.pmPos + run.docLen) {
      if (run.kind === 'token' && pmPos === run.pmPos + run.docLen) {
        return run.flatStart + run.docLen
      }
      return run.flatStart + Math.min(pmPos - run.pmPos, run.docLen)
    }
  }
  let best = 0
  for (const run of map.runs) {
    if (run.pmPos <= pmPos) best = run.flatStart + run.docLen
  }
  return Math.max(0, Math.min(best, map.docLength))
}

const isBlank = (char: string) => char === ' ' || char === '\t'

/** Which of the two texts goes on where they are compared letter by letter. */
function nextStep(from: string, to: string, leads: boolean) {
  if (leads && from !== to && isBlank(from) !== isBlank(to) && to !== '\n') {
    return { value: isBlank(from), serialized: !isBlank(from) }
  }
  return { value: from === to || to !== '\n', serialized: true }
}

// Moves an offset into a parsed `value` past the blank lines its serialization inserted
// and the indentation it changed, treating other differences as same-length rewrites. When the two
// strings do not align that way end to end, the offset is returned unmapped.
export function serializedMarkdownOffset(
  value: string,
  serialized: string,
  offset: number,
): number {
  if (value === serialized) return offset
  let index = 0
  let mapped = 0
  let target = -1
  // Only blanks so far in the line: an item's later lines get its own indentation.
  let leads = true
  while (index < value.length && mapped < serialized.length) {
    if (index === offset && target < 0) target = mapped
    const from = value[index]!
    const to = serialized[mapped]!
    const step = nextStep(from, to, leads)
    if (step.value) {
      index += 1
      if (step.serialized) leads = from === '\n' || (leads && isBlank(from))
    }
    if (step.serialized) mapped += 1
  }
  if (index !== value.length || mapped !== serialized.length) return offset
  return target < 0 ? mapped + (offset - index) : target
}

/** The way back: an offset in the serialization, in the `value` it came from. */
export function savedMarkdownOffset(
  value: string,
  serialized: string,
  offset: number,
): number {
  if (value === serialized) return offset
  let index = 0
  let mapped = 0
  let target = -1
  let leads = true
  while (index < value.length && mapped < serialized.length) {
    if (mapped === offset) target = index
    const from = value[index]!
    const step = nextStep(from, serialized[mapped]!, leads)
    if (step.value) {
      index += 1
      if (step.serialized) leads = from === '\n' || (leads && isBlank(from))
    }
    if (step.serialized) mapped += 1
  }
  const aligned = index === value.length && mapped === serialized.length
  return aligned && target >= 0 ? target : Math.min(offset, value.length)
}
