import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'

const inventory = ['hardware::list']
const sensors = ['sensor::list', 'sensor::read']
const microphones = ['microphone::list', 'microphone::record']
const speakers = ['speaker::list', 'speaker::play', 'speaker::stop']

export async function checkHardware(page, registered, call, refused) {
  await page.check('#hardware')
  await registered(inventory)
  const parts = async () => (await call('hardware::list')).parts
  const part = async kind => (await parts()).find(p => p.kind === kind)
  assert.ok((await parts()).every(p => p.functions.length === 0))
  await page.check('#sensors')
  await registered([...inventory, ...sensors])
  const battery = await part('battery')
  assert.deepEqual(battery.functions, sensors)
  assert.equal((await call('sensor::list')).sensors[0].id, battery.id)
  const reading = await call('sensor::read', { sensor: ['missing', battery.id] })
  assert.equal(reading.sensor_id, battery.id)
  assert.equal(reading.kind, 'battery')
  await page.uncheck('#sensors')
  await registered(inventory)
  assert.deepEqual((await part('battery')).functions, [])

  await page.check('#microphone')
  await registered([...inventory, ...microphones])
  const mic = await part('microphone')
  assert.deepEqual(mic.functions, microphones)
  assert.equal((await call('microphone::list')).microphones[0].id, mic.id)
  const url = new URL('/clip?signature=example', page.url()).href
  const upload = { url, headers: { 'Content-Type': 'audio/wav', 'If-None-Match': '*' } }
  const request = { microphone: ['missing', mic.id], duration_ms: 1000, upload }
  const uploads = []
  await page.route(url, route => {
    const req = route.request()
    if (req.method() === 'GET') return route.fulfill({ contentType: 'audio/wav', body: uploads[0] })
    assert.equal(req.method(), 'PUT')
    assert.equal(req.headers()['content-type'], 'audio/wav')
    assert.equal(req.headers()['if-none-match'], '*')
    assert.equal(req.headers().cookie, undefined)
    uploads.push(req.postDataBuffer())
    return route.fulfill({ status: 201 })
  })
  await refused('microphone::record', request, 'UPLOAD_NOT_ALLOWED')
  await page.check('#storage')
  await page.check('#call')
  await refused('microphone::record', request, 'NOT_AVAILABLE')
  await page.uncheck('#call')
  const light = page.locator('#recording')
  const closed = async () => {
    assert.ok(await light.isHidden())
    assert.ok(await page.evaluate(() => window.tracks.some(t => t.kind === 'audio') &&
      window.tracks.every(t => t.readyState === 'ended')))
  }
  const timed = call('microphone::record', request)
  await light.waitFor({ state: 'visible', timeout: 4000 })
  const receipt = await timed
  await closed()
  assert.equal(receipt.microphone_id, mic.id)
  assert.equal(receipt.size_bytes, uploads[0].length)
  assert.equal(receipt.sha256, createHash('sha256').update(uploads[0]).digest('hex'))
  assert.ok(receipt.duration_ms >= 500 && receipt.duration_ms <= 1000)
  assert.equal(receipt.duration_ms, Math.round((uploads[0].length - 44) / 32))
  await page.fill('#interval', '60')
  await page.locator('#interval').blur()
  await refused('microphone::record', request, 'NOT_ALLOWED_YET')
  await page.fill('#interval', '0')
  await page.locator('#interval').blur()
  const early = call('microphone::record', { ...request, duration_ms: 60000 })
  await light.waitFor({ state: 'visible', timeout: 4000 })
  await page.waitForTimeout(300)
  await page.click('#stop-recording')
  const stopped = await early
  assert.ok(stopped.duration_ms > 0 && stopped.duration_ms < 5000)
  await closed()
  assert.equal(uploads.length, 2)
  const dropped = assert.rejects(call('microphone::record', { ...request, duration_ms: 60000 }))
  await light.waitFor({ state: 'visible', timeout: 4000 })
  await page.waitForTimeout(300)
  await page.uncheck('#microphone')
  await dropped
  await closed()
  assert.equal(uploads.length, 2)
  // Switched off while it is being sent: the request itself ends.
  await page.check('#microphone')
  await registered([...inventory, ...microphones])
  const slow = new URL('/slow?signature=example', page.url()).href
  const sending = new Promise(resolve => page.route(slow, resolve))
  const ended = page.waitForEvent('requestfailed', request => request.url() === slow)
  const halfway = assert.rejects(call('microphone::record', { ...request, upload: { ...upload, url: slow } }))
  await sending
  await page.uncheck('#microphone')
  await Promise.all([ended, halfway])
  await closed()
  await registered(inventory)
  assert.deepEqual((await part('microphone')).functions, [])

  await page.check('#speaker')
  await registered([...inventory, ...speakers])
  const output = await part('speaker')
  assert.deepEqual(output.functions, speakers)
  assert.equal((await call('speaker::list')).speakers[0].id, output.id)
  const play = { id: 'once', audio: { audio_base64: uploads[0].toString('base64'), mime: 'audio/wav' } }
  for (const selector of ['#quiet', '#call']) {
    await page.check(selector)
    await refused('speaker::play', play, 'NOT_AVAILABLE')
    await page.uncheck(selector)
  }
  const [first, again] = await Promise.all([call('speaker::play', play), call('speaker::play', play)])
  assert.deepEqual(first, again)
  assert.equal(first.speaker_id, output.id)
  assert.equal(await page.evaluate(() => window.starts), 1)
  assert.equal((await call('speaker::stop', { id: play.id })).stopped, true)
  await page.locator('#playing').waitFor({ state: 'hidden' })
  assert.equal((await call('speaker::stop', { id: play.id })).stopped, false)
  assert.deepEqual(await call('speaker::play', play), first)
  assert.equal(await page.evaluate(() => window.starts), 1)
  await page.uncheck('#storage')
  const download = { id: 'download', audio: { url } }
  await refused('speaker::play', download, 'LINK_NOT_ALLOWED')
  await page.check('#storage')
  await call('speaker::play', download)
  assert.equal(await page.evaluate(() => window.starts), 2)
  await page.uncheck('#speaker')
  await page.uncheck('#hardware')
  await registered([])

  // The engine admits one provider. Let a second tab take over the same
  // namespace and retry the call whose first answer was lost.
  const other = await page.context().newPage()
  try {
    await other.goto(page.url())
    await other.waitForFunction(() => document.querySelector('output').textContent.endsWith('· connected'))
    await registered([])
    await other.check('#speaker')
    await registered(speakers)
    assert.deepEqual(await call('speaker::play', play), first)
    assert.equal(await other.evaluate(() => window.starts), 0)
    await other.uncheck('#speaker')
    await registered([])
  } finally {
    await other.close()
  }
}
