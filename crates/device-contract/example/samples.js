// The audio thread keeps time even when the page is busy. Send mono samples
// to the page, never to the output.
class Samples extends AudioWorkletProcessor {
  constructor(options) {
    super()
    this.left = options.processorOptions.frames
  }

  process(inputs) {
    const input = inputs[0][0]
    if (input) {
      const samples = input.slice(0, this.left)
      this.port.postMessage(samples, [samples.buffer])
      this.left -= Math.min(input.length, this.left)
    }
    return this.left > 0
  }
}
registerProcessor('samples', Samples)
