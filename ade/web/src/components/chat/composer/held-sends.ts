/** A page insert waits beside the draft. A break makes it draft-only,
 * even if another composer takes over the same chat. */
export interface HeldSend {
  text: string
  forDraft?: boolean
}

export function takeDraftInserts(held: HeldSend[]) {
  const draft = held.filter((one) => one.forDraft)
  if (draft.length)
    held.splice(0, held.length, ...held.filter((one) => !one.forDraft))
  return draft
}

export function nextHeldText(held: HeldSend[]) {
  if (!held[0]?.forDraft) return held.shift()?.text
  const next = held.findIndex((one) => !one.forDraft)
  return next < 0 ? undefined : held.splice(next, 1)[0]?.text
}
