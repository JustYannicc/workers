import type { Item } from '../types'
import { failure } from './basics.ts'
import type { Detail } from './details.ts'
import { makeDetail } from './details-others.ts'
import { issues } from './issues.ts'
import { harborPulls } from './pulls-harbor.ts'
import { pierPulls } from './pulls-pier.ts'

export const rows: Item[] = [...harborPulls, ...pierPulls, ...issues]
const details = new Map<string, Detail>()

export function rowOf(id: string): Item {
  const row = rows.find((one) => one.id === String(id).toLowerCase())
  if (row) return row
  throw failure('not_found', "Not found, or this account can't see it.")
}

/** Made when somebody asks for it, and kept, so that writes stay. */
export function detailOf(item: Item): Detail {
  let detail = details.get(item.id)
  if (!detail) {
    detail = makeDetail(item)
    details.set(item.id, detail)
  }
  return detail
}

/** A new row and a new detail each time: a page sees that they changed. */
export function change(
  id: string,
  row: Partial<Item>,
  detail: Partial<Detail> = {},
): Item {
  const before = rowOf(id)
  details.set(before.id, { ...detailOf(before), ...detail })
  const item = { ...before, updated_at: new Date().toISOString(), ...row }
  rows[rows.indexOf(before)] = item
  return item
}
