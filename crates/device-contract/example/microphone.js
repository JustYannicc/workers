import { allowed, call, choices, microphones, transfer } from './hardware.js'

const light = document.querySelector('#recording')
const stop = document.querySelector('#stop-recording')
const interval = document.querySelector('#interval')
interval.value = localStorage.getItem('iii:record-interval') ?? '0'
interval.onchange = () => {
  if (interval.value && interval.checkValidity()) localStorage.setItem('iii:record-interval', interval.value)
  else interval.value = localStorage.getItem('iii:record-interval') ?? '0'
}

function destination(upload) {
  const url = allowed(upload?.url, 'UPLOAD_NOT_ALLOWED')
  const headers = upload.headers
  if (headers?.['Content-Type'] !== 'audio/wav') throw new Error('NOT_AVAILABLE: Ask for audio/wav.')
  const send = { 'Content-Type': 'audio/wav' }
  for (const key of Object.keys(headers)) {
    if (key === 'Content-Type') continue
    if (key === 'If-None-Match' && headers[key] === '*') send[key] = '*'
    else if (key === 'x-goog-if-generation-match' && headers[key] === '0') send[key] = '0'
    else throw new Error('Give only the signed upload headers.')
  }
  return { url, headers: send }
}

async function open(microphone, signal) {
  const inputs = (await microphones()).microphones
  for (const id of choices(microphone, inputs)) {
    signal.throwIfAborted()
    if (call.checked) break
    try {
      const audio = id === 'default' ? true : { deviceId: { exact: id } }
      const stream = await navigator.mediaDevices.getUserMedia({ audio })
      return { id, stream }
    } catch (error) {
      if (error.name === 'NotAllowedError') throw new Error('PERMISSION_MISSING: Allow the microphone.')
    }
  }
  throw new Error('NOT_AVAILABLE: Check the microphone and end any call.')
}

function wav(samples, rate) {
  const bytes = new ArrayBuffer(44 + samples.length * 2)
  const view = new DataView(bytes)
  function label(offset, text) {
    new Uint8Array(bytes, offset, text.length).set(new TextEncoder().encode(text))
  }
  label(0, 'RIFF')
  view.setUint32(4, bytes.byteLength - 8, true)
  label(8, 'WAVEfmt ')
  view.setUint32(16, 16, true)
  view.setUint16(20, 1, true)
  view.setUint16(22, 1, true)
  view.setUint32(24, rate, true)
  view.setUint32(28, rate * 2, true)
  view.setUint16(32, 2, true)
  view.setUint16(34, 16, true)
  label(36, 'data')
  view.setUint32(40, samples.length * 2, true)
  samples.forEach((sample, i) => view.setInt16(44 + i * 2, sample, true))
  return bytes
}

async function capture(microphone, duration, signal) {
  const context = new AudioContext({ sampleRate: 16000 })
  let stream, timer
  const cleanup = new AbortController()
  try {
    await context.audioWorklet.addModule('./samples.js')
    await context.resume()
    const opened = await open(microphone, signal)
    stream = opened.stream
    signal.throwIfAborted()
    if (call.checked) throw new Error('NOT_AVAILABLE: A call is in progress.')
    const track = stream.getAudioTracks()[0]
    const microphone_id = track.getSettings().deviceId || opened.id
    const frames = Math.round(context.sampleRate * duration / 1000)
    const node = new AudioWorkletNode(context, 'samples', { processorOptions: { frames } })
    const samples = new Int16Array(frames)
    let count = 0
    const started_at_ms = Date.now()
    light.hidden = false
    await new Promise((resolve, reject) => {
      const options = { signal: cleanup.signal }
      const interrupted = () => reject(new Error('NOT_AVAILABLE: Recording interrupted.'))
      // Switching off throws the recording away. Only Stop sends it.
      signal.addEventListener('abort', interrupted, options)
      stop.addEventListener('click', resolve, options)
      call.addEventListener('change', interrupted, options)
      track.addEventListener('ended', interrupted, options)
      track.addEventListener('mute', interrupted, options)
      node.onprocessorerror = interrupted
      node.port.onmessage = ({ data }) => {
        for (const sample of data) samples[count++] = Math.round(Math.max(-1, Math.min(1, sample)) * 32767)
        if (count === frames) resolve()
      }
      timer = setTimeout(resolve, duration)
      context.createMediaStreamSource(stream).connect(node).connect(context.destination)
    })
    if (!count) throw new Error('NOT_AVAILABLE: No audio received.')
    const actual = samples.subarray(0, count)
    return {
      microphone_id, started_at_ms, silent: !actual.some(n => n !== 0),
      duration_ms: Math.max(1, Math.round(count * 1000 / context.sampleRate)),
      body: wav(actual, context.sampleRate),
    }
  } finally {
    stream?.getTracks().forEach(track => track.stop())
    light.hidden = true
    cleanup.abort()
    clearTimeout(timer)
    await context.close()
  }
}

export async function record({ microphone, duration_ms, upload }, signal) {
  if (!Number.isInteger(duration_ms) || duration_ms < 1000 || duration_ms > 60000) {
    throw new Error('Give a duration from 1000 to 60000 ms.')
  }
  const { url, headers } = destination(upload)
  return navigator.locks.request('iii:microphone', { ifAvailable: true }, async lock => {
    if (!lock || call.checked) throw new Error('NOT_AVAILABLE: End the call or recording first.')
    const last = Number(localStorage.getItem('iii:last-recording'))
    const wait = last + Number(localStorage.getItem('iii:record-interval')) * 1000 - Date.now()
    if (wait > 0) throw new Error('NOT_ALLOWED_YET: retry_after_ms=' + wait + ' Try again later.')
    const { body, ...details } = await capture(microphone, duration_ms, signal)
    signal.throwIfAborted()
    const hash = await crypto.subtle.digest('SHA-256', body)
    const sha256 = Array.from(new Uint8Array(hash), b => b.toString(16).padStart(2, '0')).join('')
    const target = allowed(url.href, 'UPLOAD_NOT_ALLOWED')
    // A lost answer may still mean the bytes reached storage.
    localStorage.setItem('iii:last-recording', String(Date.now()))
    const response = await fetch(target, { ...transfer, method: 'PUT', headers, body, signal }).catch(() => null)
    if (!response?.ok) throw new Error('NOT_AVAILABLE: Check the upload in storage.')
    return { ...details, mime: 'audio/wav', size_bytes: body.byteLength, sha256 }
  })
}
