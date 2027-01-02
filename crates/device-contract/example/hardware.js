export function choices(value, devices) {
  const ids = value === undefined ? devices.map(d => d.id) : Array.isArray(value) ? value : [value]
  if (value !== undefined && (!ids.length || ids.some(id => !id || typeof id !== 'string'))) {
    throw new Error('Give at least one id.')
  }
  const available = ids.filter(id => devices.some(d => d.connected && id === d.id))
  if (!available.length) throw new Error('NOT_AVAILABLE: Check the device.')
  return available
}

export async function microphones() {
  const devices = await navigator.mediaDevices?.enumerateDevices()
  if (!devices) throw new Error('NOT_AVAILABLE: Open the page on localhost or HTTPS.')
  return {
    microphones: devices.filter(d => d.kind === 'audioinput').map((d, i) => ({
      id: d.deviceId || 'default', name: 'Microphone ' + (i + 1), connected: true,
    })),
  }
}

export function speakers() {
  return { speakers: [{ id: 'default', name: 'System output', connected: true }] }
}

export function sensors() {
  return { sensors: navigator.getBattery ? [{ id: 'battery', name: 'Battery', connected: true, kind: 'battery' }] : [] }
}

export async function read({ sensor }) {
  const [sensor_id] = choices(sensor, sensors().sensors)
  const battery = await navigator.getBattery().catch(() => {
    throw new Error('NOT_AVAILABLE: Cannot read the battery.')
  })
  return { sensor_id, kind: 'battery', value: battery.level * 100, unit: 'percent', measured_at_ms: Date.now() }
}

export async function hardware(cameraList, abilities) {
  const parts = []
  function add(ability, kind, devices) {
    const functions = document.getElementById(ability).checked ? Object.keys(abilities[ability]) : []
    for (const { id, name, connected } of devices) parts.push({ id, name, kind, connected, functions })
  }
  const [{ cameras }, inputs] = await Promise.all([cameraList(), microphones()])
  // Browser labels can contain serial numbers.
  add('camera', 'camera', cameras.map((d, i) => ({ ...d, name: 'Camera ' + (i + 1) })))
  add('microphone', 'microphone', inputs.microphones)
  add('speaker', 'speaker', speakers().speakers)
  add('sensors', 'battery', sensors().sensors)
  return { parts }
}

export const call = document.querySelector('#call')
export const quiet = document.querySelector('#quiet')

export function allowed(link, code) {
  const engine = new URL(new URLSearchParams(location.search).get('engine'))
  engine.protocol = engine.protocol === 'wss:' ? 'https:' : 'http:'
  const origins = [engine.origin]
  if (document.querySelector('#storage').checked) origins.push(location.origin)
  if (typeof link === 'string' && /^https?:\/\/[^/?#@]+(?:[/?]|$)/i.test(link) && !/[\\#\s\p{Cc}\p{Cf}]/u.test(link)) {
    const url = URL.parse(link)
    if (url && origins.includes(url.origin)) return url
  }
  throw new Error(code + ': Choose a storage address allowed on this device.')
}

export const transfer = { credentials: 'omit', redirect: 'error', referrerPolicy: 'no-referrer' }
