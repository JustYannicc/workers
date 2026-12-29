import { registerWorker } from 'iii-sdk'
import { registerAssets, worker } from './assets.mjs'

const iii = registerWorker(process.env.III_URL ?? process.env.III_ENGINE_URL, {
  workerName: worker,
  workerDescription: 'Two ways to list chats in the ADE console.',
})

registerAssets(iii)

async function shutdown() {
  await iii.shutdown()
  process.exit(0)
}

process.once('SIGINT', shutdown)
process.once('SIGTERM', shutdown)
