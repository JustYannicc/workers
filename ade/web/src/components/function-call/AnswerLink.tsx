import { buttonVariants } from '@/components/shadcn/button'
import { cn } from '@/lib/utils'
import type { AnswerPlace } from '@/types/chat'

/** Stands where a held call's buttons are when it is answered elsewhere. */
export function AnswerLink({ place }: { place: AnswerPlace }) {
  return (
    <div
      className="flex flex-wrap items-center gap-2 font-inter text-body text-ink-faint [overflow-wrap:anywhere]"
      data-answer-at=""
    >
      {/* A long name wraps instead of leaving a phone's screen. */}
      <a
        href={place.href}
        target="_blank"
        rel="noopener noreferrer"
        className={cn(
          buttonVariants(),
          'h-auto min-h-control-md shrink whitespace-normal py-1',
        )}
      >
        <span>
          Answer it in <bdi>{place.name}</bdi>
        </span>
      </a>
      <span>{new URL(place.href).host}</span>
    </div>
  )
}
