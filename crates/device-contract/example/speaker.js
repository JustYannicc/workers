import { allowed, call, choices, quiet, speakers, transfer } from './hardware.js'

const indicator = document.querySelector('#playing')
const level = document.querySelector('#volume')
const active = new Map()
let context, gain

function silence() {
  for (const source of active.values()) source.stop()
}

call.onchange = quiet.onchange = silence
level.oninput = () => {
  if (gain) gain.gain.value = Number(level.value)
}

export function enableSpeaker(signal) {
  context = new AudioContext()
  gain = context.createGain()
  gain.gain.value = Number(level.value)
  gain.connect(context.destination)
  signal.addEventListener('abort', () => {
    silence()
    active.clear()
    indicator.hidden = true
    context.close()
  })
}

function checkId(id) {
  if (typeof id !== 'string' || !id || [...id].length > 128) throw new Error('Give an id of 1 to 128 characters.')
}

export function stop({ id }) {
  checkId(id)
  const source = active.get(id)
  source?.stop()
  return { stopped: Boolean(source) }
}

function available(signal) {
  signal.throwIfAborted()
  if (call.checked) throw new Error('NOT_AVAILABLE: A call is in progress.')
  if (quiet.checked) throw new Error('NOT_AVAILABLE: Quiet mode is on.')
}

async function bytes(audio, signal) {
  if (audio?.url !== undefined && audio.audio_base64 === undefined && audio.mime === undefined) {
    const url = allowed(audio.url, 'LINK_NOT_ALLOWED')
    const response = await fetch(url, { ...transfer, signal }).catch(() => null)
    if (!response?.ok) throw new Error('NOT_AVAILABLE: Check the audio link.')
    return response.arrayBuffer()
  }
  const data = audio?.audio_base64
  if (audio?.url !== undefined || typeof data !== 'string' || data.length > 200000 || data.length % 4 !== 0 ||
      !/^[A-Za-z0-9+/]+={0,2}$/.test(data) || !['audio/wav', 'audio/mpeg', 'audio/webm', 'audio/ogg', 'audio/mp4'].includes(audio.mime)) {
    throw new Error('Give audio_base64 with mime or a signed GET link.')
  }
  return Uint8Array.from(atob(data), c => c.charCodeAt(0)).buffer
}

export async function play({ id, speaker, audio }, signal) {
  checkId(id)
  const key = 'iii-play:' + id
  // Tabs share storage. Keep the check, claim and start under one lock.
  return navigator.locks.request(key, { signal }, async () => {
    const last = JSON.parse(localStorage.getItem(key))
    if (last) return last
    available(signal)
    const [speaker_id] = choices(speaker, speakers().speakers)
    const data = await bytes(audio, signal)
    const buffer = await context.decodeAudioData(data).catch(() => null)
    if (!buffer || !buffer.duration || buffer.duration > 60) throw new Error('NOT_AVAILABLE: Give up to 60 seconds of audio.')
    available(signal)
    if (context.state !== 'running' || active.size) throw new Error('NOT_AVAILABLE: Check the speaker or stop playback first.')
    const source = context.createBufferSource()
    source.buffer = buffer
    source.connect(gain)
    source.onended = () => {
      active.delete(id)
      indicator.hidden = !active.size
    }
    const answer = { speaker_id, duration_ms: Math.max(1, Math.round(buffer.duration * 1000)) }
    localStorage.setItem(key, JSON.stringify(answer))
    try {
      source.start()
    } catch {
      localStorage.removeItem(key)
      throw new Error('NOT_AVAILABLE: Check the speaker.')
    }
    active.set(id, source)
    indicator.hidden = false
    return answer
  })
}
