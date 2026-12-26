import { expect, it } from 'vitest'
import { askedFor } from './places'

const at = (worker: string, host: string, provider = worker) => ({
  worker,
  host,
  provider,
})
const SOURCES = [
  at('github', 'github.com'),
  at('gitlab', 'gitlab.com'),
  at('gitlab', 'code.example'),
]
const WORKERS = ['github', 'gitlab']

it('asks everybody for everything while no place is chosen', () => {
  expect(askedFor(WORKERS, SOURCES, [])).toEqual([
    { worker: 'github' },
    { worker: 'gitlab' },
  ])
})

it('asks each worker for what is on its own hosts, and says on which', () => {
  const places = [
    { host: 'github.com', scope: 'acme/shop' },
    { host: 'GitLab.com', scope: 'acme/web/shop' },
    { host: 'code.example', scope: 'acme/web/shop' },
  ]
  expect(askedFor(WORKERS, SOURCES, places)).toEqual([
    { worker: 'github', places: ['acme/shop'] },
    {
      worker: 'gitlab',
      places: ['GitLab.com/acme/web/shop', 'code.example/acme/web/shop'],
    },
  ])
})

it('tells nobody of a place on another service', () => {
  const place = { host: 'github.com', scope: 'acme/secret' }
  expect(askedFor(WORKERS, SOURCES, [place])).toEqual([
    { worker: 'github', places: ['acme/secret'] },
  ])
  // Nobody is signed in there any more.
  expect(askedFor(['gitlab'], SOURCES, [place])).toEqual([])
})

it('looks for a place on the GitHub it is on', () => {
  const both = [
    at('github', 'github.com'),
    at('github', 'git.example.com', 'github'),
  ]
  const places = both.map(({ host }) => ({ host, scope: 'acme/shop' }))
  expect(askedFor(['github'], both, places)).toEqual([
    { worker: 'github', places: ['acme/shop', 'git.example.com/acme/shop'] },
  ])
  // Its only one needs no name.
  expect(askedFor(['github'], [both[1]], [places[1]])).toEqual([
    { worker: 'github', places: ['acme/shop'] },
  ])
})
