import { formatPatch, structuredPatch } from 'diff'

/** A changed file with both of its sides, from which its patch is made. */
export interface CodeFile {
  path: string
  was?: string
  /** Missing on the side where the file doesn't exist. */
  old?: string
  new?: string
  /** Not text: there are no sides and no patch. */
  picture?: 'added' | 'modified'
  additions: number
  deletions: number
  viewed?: boolean
  changed_since?: boolean
}

/** Above this a list says `too_big`, and the file is asked for by its path. */
export const MOST_LINES = 2_000

const hunksOf = ({ path, was, old = '', new: now = '' }: CodeFile) =>
  structuredPatch(was ?? path, path, old, now, undefined, undefined, {
    context: 3,
  })

const patches = new WeakMap<CodeFile, string>()

/** The hunks alone, from the first `@@` on, as GitHub gives them. */
export function patchOf(file: CodeFile): string | null {
  if (file.picture || file.old === file.new) return null
  let patch = patches.get(file)
  if (patch === undefined) {
    const whole = formatPatch(hunksOf(file))
    patch = whole.slice(whole.indexOf('@@')).replace(/\n$/, '')
    patches.set(file, patch)
  }
  return patch
}

/** A file written by hand: its lines are counted, not claimed. */
export function written(
  file: Omit<CodeFile, 'additions' | 'deletions'>,
): CodeFile {
  const lines = hunksOf({ ...file, additions: 0, deletions: 0 }).hunks.flatMap(
    (hunk) => hunk.lines,
  )
  return {
    ...file,
    additions: lines.filter((line) => line.startsWith('+')).length,
    deletions: lines.filter((line) => line.startsWith('-')).length,
  }
}

type Line = 'kept' | 'before' | 'after'
const script =
  (end: string, start: string) => (line: Line, n: number, name: string) =>
    ({
      kept: `${start} ${name}Berth${n} = plan.at(${n})${end}`,
      before: `${start} ${name}Step${n} = read(${n})${end}`,
      after: `${start} ${name}Step${n} = plan.step(${n}, 'winter')${end}`,
    })[line]
const LANGUAGES: Record<
  string,
  (line: Line, n: number, name: string) => string
> = {
  rs: script(';', 'let'),
  css: (line, n, name) =>
    ({
      kept: `.${name}-berth-${n} { order: ${n}; }`,
      before: `.${name}-step-${n} { margin: ${n}px; }`,
      after: `.${name}-step-${n} { gap: calc(var(--step) * ${n}); }`,
    })[line],
  json: (line, n, name) =>
    ({
      kept: `  "${name}-berth-${n}": ${n},`,
      before: `  "${name}-step-${n}": "by hand",`,
      after: `  "${name}-step-${n}": { "plan": "winter", "at": ${n} },`,
    })[line],
  md: (line, n, name) =>
    ({
      kept: `- Berth ${n} of the ${name} stays as it is.`,
      before: `- Step ${n} of the ${name} is done by hand.`,
      after: `- Step ${n} of the ${name} follows the winter plan.`,
    })[line],
}
const typescript = script('', 'const')

/** A file with exactly so many lines added and removed, in several places. */
export function filled(
  path: string,
  additions: number,
  deletions: number,
): CodeFile {
  const [name, extension] = (path.split('/').pop() ?? path).split('.')
  const line = LANGUAGES[extension] ?? typescript
  const word = name.replace(/[^a-z]/gi, '')
  const old: string[] = []
  const now: string[] = []
  const places = Math.max(1, Math.ceil(Math.max(additions, deletions) / 14))
  const share = (all: number, place: number) => [
    Math.floor((all * place) / places),
    Math.floor((all * (place + 1)) / places),
  ]
  let kept = 0
  const keep = (count: number) => {
    for (let i = 0; i < count; i += 1) {
      kept += 1
      const text = line('kept', kept, word)
      old.push(text)
      now.push(text)
    }
  }
  for (let place = 0; place < places; place += 1) {
    keep(9)
    const [fromOld, toOld] = share(deletions, place)
    for (let n = fromOld; n < toOld; n += 1) old.push(line('before', n, word))
    const [fromNew, toNew] = share(additions, place)
    for (let n = fromNew; n < toNew; n += 1) now.push(line('after', n, word))
  }
  keep(12)
  return {
    path,
    old: `${old.join('\n')}\n`,
    new: `${now.join('\n')}\n`,
    additions,
    deletions,
  }
}
