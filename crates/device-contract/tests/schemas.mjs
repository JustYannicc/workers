import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import Ajv from 'ajv'

const root = fileURLToPath(new URL('../', import.meta.url))
export const ajv = new Ajv({ strict: false, validateFormats: false })
const read = path => readFile(join(root, path), 'utf8')
const schemas = new Map()
export async function schema(id) {
  if (!schemas.has(id)) schemas.set(id, JSON.parse(await read('schemas/' + id.replace('::', '.') + '.json')))
  return schemas.get(id)
}

// Check the examples in the same language as a page reading the schemas.
const cases = JSON.parse(await read('fixtures/cases.json'), (_, v) =>
  v?.repeat && Number.isInteger(v.times) ? v.repeat.repeat(v.times) : v)
for (const { function_id, name, request, result } of cases.requests) {
  const { request_schema } = await schema(function_id)
  assert.equal(ajv.validate(request_schema, request), result !== 'invalid', name + ': ' + ajv.errorsText())
}
for (const { function_id, name, response, valid } of cases.responses) {
  const { response_schema } = await schema(function_id)
  assert.equal(ajv.validate(response_schema, response), valid, name + ': ' + ajv.errorsText())
}
for (const { function_id, name, read, valid } of cases.read_errors) {
  const { error_codes, read_error_schemas } = await schema(function_id)
  assert.ok(error_codes.includes(read.code))
  const shape = read_error_schemas?.[read.code]
  if (shape) assert.equal(ajv.validate(shape, read), valid, name)
}
for (const { function_id, name, wire, read } of cases.wire_errors) {
  const { wire_error_schema, read_error_schemas } = await schema(function_id)
  assert.ok(ajv.validate(wire_error_schema, wire), name)
  const shape = read_error_schemas?.[read?.code]
  if (shape) assert.ok(ajv.validate(shape, read), name)
}
const total = cases.requests.length + cases.responses.length + cases.read_errors.length + cases.wire_errors.length
console.log(total + ' cases checked against the schemas.')
