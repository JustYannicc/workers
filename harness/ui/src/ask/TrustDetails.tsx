import { TriangleAlert } from '@iii-workers/icons'
import { useId, useState } from 'react'
import { trustView } from '../lib/trust'

/** Files listed before Show more. */
const SHOWN = 4

/** Above a folder trust question: what to know before the answer, what a yes
 *  is for, and what comes with the folder. */
export function TrustDetails({ trust }: { trust: unknown }) {
  const [open, setOpen] = useState(false)
  const listId = useId()
  const view = trustView(trust)
  if (!view) return null
  const { marks, countsFor, found, more } = view
  const files = open ? found : found.slice(0, SHOWN)
  const folded = found.length - files.length
  const missing = found.length > 0 ? `and ${more} more, not listed` : `${more} not listed`
  return (
    <div className="harness-ui-ask-trust">
      {marks.length > 0 ? (
        <ul className="harness-ui-ask-trust-marks">
          {marks.map(({ danger, text }, index) => (
            <li key={`${index}:${text}`} data-danger={danger || undefined}>
              <TriangleAlert size={16} aria-hidden />
              <span>{text}</span>
            </li>
          ))}
        </ul>
      ) : null}
      {countsFor ? <p className="harness-ui-ask-note">{countsFor}</p> : null}
      {found.length > 0 || more > 0 ? (
        <div className="harness-ui-ask-detail-wrap">
          <p className="harness-ui-ask-note">Comes with it:</p>
          <ul id={listId} className="harness-ui-ask-trust-found">
            {files.map(({ file, what }, index) => (
              <li key={`${index}:${file}`}>
                <span className="harness-ui-ask-trust-file">{file}</span>
                {what ? <span> {what}</span> : null}
              </li>
            ))}
          </ul>
          {found.length > SHOWN ? (
            <button
              type="button"
              className="harness-ui-ask-more"
              aria-expanded={open}
              aria-controls={listId}
              onClick={() => setOpen((value) => !value)}
            >
              {open ? 'Show less' : `Show ${folded} more`}
            </button>
          ) : null}
          {more > 0 ? <p className="harness-ui-ask-note">{missing}</p> : null}
        </div>
      ) : null}
    </div>
  )
}
