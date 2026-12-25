import type { Item } from '../types'
import { crane, ferry, lantern, type Place, tides } from './basics.ts'
import { type CodeFile, filled, written } from './code.ts'
import { lateFiles } from './code-late.ts'

const idOf = (place: Place, key: number) =>
  `pull_request:${place.host}/${place.scope}#${key}`

const METRES_OLD = `/// 潮位をフィートで返す
pub fn level(raw: i32) -> f64 {
    f64::from(raw) / 100.0 * 3.28084
}

pub const UNIT: &str = "フィート";
`
const METRES_NEW = `/// 潮位をメートルで返す
pub fn level(raw: i32) -> f64 {
    f64::from(raw) / 100.0
}

pub const UNIT: &str = "メートル";
`
const LEVER = `pub fn may_lift(wind: f64) -> bool {
    wind < 20.0
}
`
const LEVER_NEW = `/// Metres in a second. Above this the load swings.
const STRONGEST_WIND: f64 = 14.0;

pub fn may_lift(wind: f64, gusts: f64) -> bool {
    wind.max(gusts) < STRONGEST_WIND
}
`

const icons = [
  'anchor',
  'bell',
  'buoy',
  'cabin',
  'compass',
  'deck',
  'gull',
  'harbour',
  'lamp',
  'mast',
  'oar',
  'port',
  'rope',
  'sail',
  'ship',
  'tide',
  'wave',
  'wind',
]
const manyIcons = Array.from({ length: 450 }, (_, n): CodeFile => {
  const icon = icons[Math.floor(n / 25)]
  const number = String((n % 25) + 1).padStart(2, '0')
  const file = filled(
    `src/icons/${icon}/${icon}-${number}.tsx`,
    1 + (n % 3),
    1 + (n % 2),
  )
  return n % 10 === 0
    ? { ...file, was: `src/icons/old/${icon}${number}.tsx` }
    : file
})

const sets = new Map<string, CodeFile[]>([
  [idOf(ferry, 482), lateFiles],
  [
    idOf(tides, 118),
    [
      written({
        path: 'docs/単位.md',
        new: '# 単位\n\n潮位はすべてメートル。\n',
      }),
      written({ path: 'src/level.rs', old: METRES_OLD, new: METRES_NEW }),
      filled('src/stations.rs', 22, 19),
    ],
  ],
  [
    idOf(tides, 117),
    [
      filled('src/stations/read.ts', 48, 9),
      filled('src/stations/table.ts', 830, 670),
      filled('src/stations/table.json', 4_100, 160),
    ],
  ],
  [idOf(lantern, 240), manyIcons],
  [
    idOf(crane, 73),
    [
      written({ path: 'src/wind.rs', old: LEVER, new: LEVER_NEW }),
      filled('src/lever.rs', 34, 12),
      filled('docs/wind.md', 11, 2),
    ],
  ],
])

const FOLDERS = ['bookings', 'cabins', 'harbours', 'lists', 'plans', 'tickets']
const WORDS = [
  ['change', 'ts'],
  ['count', 'rs'],
  ['find', 'ts'],
  ['guide', 'md'],
  ['look', 'css'],
  ['price', 'ts'],
  ['read', 'rs'],
  ['show', 'tsx'],
  ['sort', 'ts'],
  ['store', 'ts'],
  ['words', 'ts'],
]

/** As many files and lines as the row says, the first ones with the most. */
function fromSize({ additions, deletions, files }: Size) {
  const all = (files * (files + 1)) / 2
  const share = (lines: number, n: number) => {
    const before = (count: number) =>
      Math.floor((lines * (count * files - (count * (count - 1)) / 2)) / all)
    return before(n + 1) - before(n)
  }
  return Array.from({ length: files }, (_, n): CodeFile => {
    const [word, extension] = WORDS[n % WORDS.length]
    const folder = FOLDERS[Math.floor(n / WORDS.length) % FOLDERS.length]
    const path = `src/${folder}/${word}.${extension}`
    const file = filled(path, share(additions, n), share(deletions, n))
    // Nothing left for this one: it only moved.
    return file.additions + file.deletions === 0
      ? { ...file, was: `src/old/${folder}-${word}.${extension}` }
      : file
  })
}
type Size = NonNullable<Item['size']>

/** The files of a pull request, made when somebody asks for them. */
export function codeOf(item: Item): CodeFile[] {
  let files = sets.get(item.id)
  if (!files) {
    files = fromSize(item.size ?? { additions: 74, deletions: 21, files: 5 })
    sets.set(item.id, files)
  }
  return files
}

/** The sizes of those whose code is there from the start. */
export const sizeOf = (id: string): Size | undefined => {
  const files = sets.get(id)
  return (
    files && {
      additions: files.reduce((sum, file) => sum + file.additions, 0),
      deletions: files.reduce((sum, file) => sum + file.deletions, 0),
      files: files.length,
    }
  )
}
