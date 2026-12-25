import { ExternalLink } from '@iii-workers/icons'
import type { ReactNode } from 'react'
import { webUrl } from '../ServiceLink'
import { useCode } from './code-context'

/** A link to the pull request on its service, inside a sentence. */
export function OpenThere({ children }: { children?: ReactNode }) {
  const { url, host } = useCode().answer.item
  const href = webUrl(url)
  if (!href) return null
  return (
    <a
      className="inline-flex items-center gap-1 text-primary hover:underline"
      href={href}
      target="_blank"
      rel="noopener noreferrer"
    >
      {children ?? `Open on ${host}`}
      <ExternalLink aria-hidden className="size-4" />
    </a>
  )
}
