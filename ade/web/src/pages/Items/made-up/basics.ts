import type { ItemLabel, Person, Problem, ProblemCode } from '../types'

/** Taken once, so that every age stays the same while the page is open. */
const LOADED = Date.now()
const MINUTE = 60_000
export const HOUR = 60
export const DAY = 24 * HOUR

export const ago = (minutes: number) =>
  new Date(LOADED - minutes * MINUTE).toISOString()
export const ahead = (minutes: number) => ago(-minutes)

export interface Place {
  provider: string
  host: string
  scope: string
  base: string
  private?: boolean
}

/** With its host, or on github.com without, as a list or a menu is asked for it. */
export const isIn = (
  places: readonly string[] | undefined,
  { host, scope }: { host: string; scope: string },
) =>
  !places?.length ||
  places.includes(host === 'github.com' ? scope : `${host}/${scope}`)

const onGithub = (name: string): Place => ({
  provider: 'github',
  host: 'github.com',
  scope: `made-up-harbor/${name}`,
  base: 'main',
})
const onEnterprise = (name: string): Place => ({
  provider: 'github',
  host: 'git.example.com',
  scope: `north-pier/${name}`,
  base: 'trunk',
  private: true,
})
export const ferry = onGithub('ferry')
export const tides = onGithub('tide-tables')
export const lantern = onGithub('lantern-ui')
export const warehouse = onEnterprise('warehouse')
export const crane = onEnterprise('crane-control')
export const places = [ferry, tides, lantern, warehouse, crane]

/** A square in one colour, already encoded for an address. */
const face = (letters: string, color: string) =>
  `data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 40 40'%3E%3Crect width='40' height='40' fill='${encodeURIComponent(color)}'/%3E%3Ctext x='20' y='26' font-size='16' text-anchor='middle' fill='%23fff' font-family='sans-serif'%3E${letters}%3C/text%3E%3C/svg%3E`
const person = (id: string, name: string, color?: string): Person => ({
  id,
  name,
  ...(color
    ? { avatar_url: face(name.replace(/[^A-Z]/g, '').slice(0, 2), color) }
    : {}),
})

export const mira = person('mira-holt', 'Mira Holt', '#3f6f8f')
export const tobias = person('tobias-renn', 'Tobias Renn', '#8f5a3f')
export const aiko = person('aiko-tan', 'Aiko Tan', '#5b7f4a')
export const samir = person('samir-oude', 'Samir Oude')
export const lena = person('lena-fjord', 'Lena Fjord', '#7a4f8c')
export const haru = person('haru-hoshino', '星野 春')
export const long = person(
  'maximiliane-von-der-oberen-hafenstrasse',
  'Maximiliane von der Oberen Hafenstraße',
)
export const ghost = person('ghost', 'ghost')
export const renewer = person('app/keep-fresh', 'Keep Fresh', '#444f5a')
export const checker = person('app/harbor-checks', 'Harbor Checks')
export const miraAtWork = person('mholt', 'Mira Holt', '#3f6f8f')
export const noor = person('nvahl', 'Noor Vahl', '#a0632c')
export const oskar = person('obly', 'Oskar Bly')

/** Who is signed in, by host. */
export const me: Record<string, Person> = {
  'github.com': mira,
  'git.example.com': miraAtWork,
}
export const people: Record<string, Person[]> = {
  'github.com': [mira, tobias, aiko, samir, lena, haru, long, ghost, renewer],
  'git.example.com': [miraAtWork, noor, oskar],
}

export const labels = {
  bug: { name: 'bug', color: '#d73a4a' },
  feature: { name: 'feature', color: '#0e8a16' },
  docs: { name: 'documentation', color: '#0075ca' },
  updates: { name: 'dependencies', color: '#0366d6' },
  urgent: { name: 'urgent', color: '#b60205' },
  pale: { name: 'good first issue', color: '#fef2c0' },
  access: { name: 'accessibility', color: '#5319e7' },
  long: {
    name: 'needs a decision from the people who run the harbour',
    color: '#c5def5',
  },
  plain: { name: 'later' },
} satisfies Record<string, ItemLabel>

/** An error as a worker gives it: a code, and a sentence for a person. */
export const failure = (
  code: ProblemCode,
  message: string,
  more: Partial<Problem> = {},
) => Object.assign(new Error(message), { code, ...more })
