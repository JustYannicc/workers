import { type Ref, useState } from 'react'
import {
  knownPictureSize,
  learnPictureSize,
  wouldMoveText,
} from '@/lib/picture-size'

/**
 * A Markdown picture that has its room before it is there. Seen before, it
 * takes exactly the room it took then; else 16:9, up to 480px wide (T3 Code's
 * numbers), until it is loaded. One that arrives in front of a reader stays
 * inside that room, or the text below would jump; drawn again it has its own.
 * Key it by `src`: a new address is a new picture.
 */
export function InlinePicture({
  src,
  onBroken,
  ...img
}: {
  src: string
  alt: string
  title?: string
  loading?: 'lazy'
  tabIndex?: number
  ref?: Ref<HTMLImageElement>
  /** Nothing to draw: the caller puts something else there, without room. */
  onBroken: () => void
}) {
  const [size, setSize] = useState(() => knownPictureSize(src))
  return (
    // biome-ignore lint/a11y/useAltText: `alt` is required, in `img`.
    <img
      {...img}
      className="chat-prose-image"
      src={src}
      // With both, the browser knows the ratio before the first byte.
      width={size?.width}
      height={size?.height}
      data-room={size ? undefined : 'kept'}
      onLoad={(event) => {
        const picture = event.currentTarget
        const real = learnPictureSize(src, picture)
        if (real && !wouldMoveText(picture)) setSize(real)
      }}
      onError={onBroken}
    />
  )
}
