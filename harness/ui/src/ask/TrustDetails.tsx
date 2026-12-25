import { TriangleAlert } from '@iii-workers/icons'
import { useId, useState } from 'react'
import { trustView } from '../lib/trust'

/** Files listed before Show more. */
const SHOWN = 4

/** Under a folder trust question: what to know before the answer, what the
 *  answer is for, and what the folder brings along. */
export function TrustDetails({ trust }: { trust: unknown }) {
  const [open, setOpen] = useState(false)
  const listId = useId()
  const view = trustView(trust)
  if (!view) return null
  const { marks, countsFor, found, more } = view
  const files = open ? found : found.slice(0, SHOWN)
  const folded = found.length - files.length
  return (
    <div className="harness-ui-ask-trust">
      {marks.length > 0 ? (
        <ul className="harness-ui-ask-trust-marks">
          {marks.map(({ danger, text }) => (
            <li key={text} data-danger={danger || undefined}>
              <TriangleAlert size={16} aria-hidden />
              <span>{text}</span>
            </li>
          ))}
        </ul>
      ) : null}
      {countsFor ? <p className="harness-ui-ask-note">{countsFor}</p> : null}
      {found.length > 0 || more > 0 ? (
        <div className="harness-ui-ask-detail-wrap">
          <p className="harness-ui-ask-note">This folder brings:</p>
          <ul id={listId} className="harness-ui-ask-trust-found">
            {files.map(({ file, what }, index) => (
              <li key={`${index}:${file}`}>
                <span className="harness-ui-ask-trust-file">{file}</span>
                {what ? <span> {what}</span> : null}
              </li>
            ))}
            {more > 0 && folded === 0 ? <li>and {more} more</li> : null}
          </ul>
          {found.length > SHOWN ? (
            <button
              type="button"
              className="harness-ui-ask-more"
              aria-expanded={open}
              aria-controls={listId}
              onClick={() => setOpen((value) => !value)}
            >
              {open ? 'Show less' : `Show ${folded + more} more`}
            </button>
          ) : null}
        </div>
      ) : null}
    </div>
  )
}
