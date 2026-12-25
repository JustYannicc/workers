/**
 * How long a chat that moves between windows waits for what. All in one place
 * because the longest one is the sum of others: a main window must not count
 * a chat as gone while its window is still allowed to be giving it back.
 */

/** One read or save of a draft on the session. */
export const DRAFT_CALL_MS = 10_000
/** The longest messages being sent, files being stored or a save hold it up, each. */
export const SEND_WAIT_MS = 30_000
/** A window that just opened has its list of chats on the way. */
export const LIST_WAIT_MS = 5_000
export const LIST_CHECK_MS = 50

/** A chat's window that says nothing for so long is gone. */
export const ANSWER_MS = 2_000
/**
 * One that answered has as long as everything it may wait for: taking a draft
 * over itself (sends, files, a running save, then two reads, a save, its list),
 * and giving it back (sends, files, a running save, then its own save).
 */
export const GIVING_BACK_MS =
  6 * SEND_WAIT_MS + 4 * DRAFT_CALL_MS + LIST_WAIT_MS + 5_000

/** A window only hinted at that says nothing for so long is not there. */
export const HINT_MS = 1_000
/** A window that has not shown its chat by then is given up. */
export const OPENING_MS = 30_000
export const OPENING_CHECK_MS = 500
