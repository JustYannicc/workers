import { describe, expect, it } from 'vitest'
import { updateReasons } from './update-reasons'

const checkedAt = '2026-06-05T08:00:00+02:00'
const item = {
  name: 'sample',
  current: '1.0.0',
  latest: '1.1.0',
  reason: 'Waiting for review',
}
const row = { name: item.name, version: item.current, resolved: null }
const lookup = updateReasons({ checkedAt, packages: [item] })

describe('Registry package update notes', () => {
  it('matches a pin or a resolved channel and includes the report time', () => {
    const note = { checkedAt, reason: item.reason }
    expect(lookup(row, item.latest)).toEqual(note)
    expect(
      lookup(
        { ...row, version: 'latest', resolved: item.current },
        item.latest,
      ),
    ).toEqual(note)
  })
  it('ignores other packages, versions, and rows without an update', () => {
    expect(lookup({ ...row, name: 'other' }, item.latest)).toBeNull()
    expect(lookup({ ...row, version: '1.0.1' }, item.latest)).toBeNull()
    expect(lookup(row, '1.2.0')).toBeNull()
    expect(lookup(row, null)).toBeNull()
  })
  it('drops missing, malformed and ambiguous reports', () => {
    for (const bad of [
      null,
      {},
      { checkedAt, packages: [null] },
      { checkedAt, packages: [item, item] },
    ]) {
      expect(updateReasons(bad)(row, item.latest)).toBeNull()
    }
  })
})
