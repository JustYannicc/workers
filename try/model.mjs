// A made-up model, so that sending a message works without any key: an OpenAI-style server on this computer
// that answers from the texts below. provider-llamacpp talks to it. Nothing leaves the computer.
import { createServer } from 'node:http'

const PORT = Number(process.env.TRY_MODEL_PORT ?? 18180)
const wait = (ms) => new Promise((done) => setTimeout(done, ms))

const ANSWERS = [
  [/\b(table|compare)\b/i, 'Here is the comparison:\n\n| Way | Pages at once | Good for |\n|---|---:|---|\n| Offset | 50 | small lists |\n| Cursor | 200 | long lists that change |\n| Everything | all | exports |\n\nFor the order list I would take the **cursor**.'],
  [/\b(code|function|write)\b/i, 'This adds up the cart in cents:\n\n```ts\nexport function total(items: { cents: number; count: number }[]): number {\n  return items.reduce((sum, item) => sum + item.cents * item.count, 0)\n}\n```\n\n`README.md:3` says why it counts in cents.'],
  [/\b(long|story)\b/i, Array.from({ length: 14 }, (_, i) => `### Part ${i + 1}\n\nThe harbour shop opens at seven. The first boats are in, and somebody has to count the crates before the vans come. This part is long on purpose, so you can scroll while it is still being written.`).join('\n\n')],
]
const DEFAULT =
  'I am a made-up model: my answers are written down in `try/model.mjs`, and nothing leaves this computer.\n\nTry one of these:\n\n- **"compare them in a table"** for a table\n- **"write the code"** for a code block\n- **"a long story"** for a long answer, to scroll, stop or steer\n\nEverything around me is real: the chat list, the message box, the settings and the panels.'

const textOf = (content) =>
  typeof content === 'string' ? content : (content ?? []).map((part) => part.text ?? '').join(' ')

function answerFor(body) {
  // Since the last answer: iii can add a note of its own behind the person's message.
  const messages = body.messages ?? []
  const asked = messages
    .slice(messages.findLastIndex((m) => m.role === 'assistant') + 1)
    .filter((m) => m.role === 'user')
    .map((m) => textOf(m.content))
  const answers = asked.map((text) => ANSWERS.find(([words]) => words.test(text))?.[1])
  return answers.findLast(Boolean) ?? DEFAULT
}

async function read(request) {
  let text = ''
  for await (const part of request) text += part
  return JSON.parse(text || '{}')
}

createServer(async (request, response) => {
  const json = (value) => {
    response.setHeader('content-type', 'application/json')
    response.end(JSON.stringify(value))
  }
  if (request.url.endsWith('/models'))
    return json({ object: 'list', data: [{ id: 'made-up-model', object: 'model', meta: { n_ctx_train: 65536 } }] })
  if (request.url.endsWith('/props')) return json({ default_generation_settings: { n_ctx: 65536 } })
  if (!request.url.endsWith('/chat/completions')) return json({ status: 'ok' })
  let body
  try {
    body = await read(request)
  } catch {
    response.statusCode = 400
    return json({ error: { message: 'not JSON' } })
  }
  const answer = answerFor(body)
  const usage = { prompt_tokens: 900, completion_tokens: Math.ceil(answer.length / 4), total_tokens: 900 + Math.ceil(answer.length / 4) }
  if (!body.stream)
    return json({ choices: [{ index: 0, message: { role: 'assistant', content: answer }, finish_reason: 'stop' }], usage })
  response.setHeader('content-type', 'text/event-stream')
  const send = (delta, finish = null, more = {}) =>
    response.write(`data: ${JSON.stringify({ choices: [{ index: 0, delta, finish_reason: finish }], ...more })}\n\n`)
  for (const piece of answer.match(/\S+\s*/g)) {
    if (response.destroyed) return
    send({ content: piece })
    await wait(28)
  }
  send({}, 'stop', { usage })
  response.end('data: [DONE]\n\n')
}).listen(PORT, '127.0.0.1', () => console.log(`made-up model on 127.0.0.1:${PORT}`))
