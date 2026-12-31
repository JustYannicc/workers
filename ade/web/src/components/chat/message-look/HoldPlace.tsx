import { Component, type ReactNode, type RefObject } from 'react'

interface Props {
  list: RefObject<HTMLElement | null>
  /** What the rows are drawn in: a change of it moves them all. */
  look: unknown
  /** Off where the list corrects its offset itself, row by row. */
  active: boolean
  children: ReactNode
}

/** A row and how far below the list's top edge it began. */
type Held = { row: string; top: number } | null

const rowsOf = (list: HTMLElement) => [
  ...list.querySelectorAll<HTMLElement>('[data-message-row]'),
]

/**
 * Keeps the message at the top edge where it is while every row changes its
 * height at once. A reader at the end stays there: the list follows its end.
 */
export class HoldPlace extends Component<Props> {
  getSnapshotBeforeUpdate(before: Props): Held {
    const list = this.props.list.current
    if (!this.props.active || !list || before.look === this.props.look)
      return null
    if (list.scrollHeight - list.scrollTop - list.clientHeight < 2) return null
    const edge = list.getBoundingClientRect().top
    for (const element of rowsOf(list)) {
      const { top, bottom } = element.getBoundingClientRect()
      const row = element.dataset.messageRow
      if (bottom > edge && row !== undefined) return { row, top: top - edge }
    }
    return null
  }

  componentDidUpdate(_: Props, __: object, held: Held) {
    const list = this.props.list.current
    if (!held || !list) return
    const element = rowsOf(list).find(
      ({ dataset }) => dataset.messageRow === held.row,
    )
    if (!element) return
    const top =
      element.getBoundingClientRect().top - list.getBoundingClientRect().top
    list.scrollTop += top - held.top
  }

  render() {
    return this.props.children
  }
}
