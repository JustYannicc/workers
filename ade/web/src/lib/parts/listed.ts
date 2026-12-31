import list from './parts.json'

/**
 * Every part of the console that comes in more than one look. The ADE worker
 * makes the entries in `configuration` from the same list (`parts.rs`), and
 * Settings has a line for each. A new part is one entry there, a
 * `createPartKind` with its id, and one import in `kinds.ts`.
 */
export interface ListedPart {
  /** Its entry in `configuration`. */
  id: string
  /** What a person calls it. */
  name: string
  /** The file under `src` that draws the chosen look. It gives what it draws a
   *  `key` per look, or one look goes on in what the other left. */
  place: string
  /** The section of Settings with how it behaves, if it has one. */
  settings?: string
}
export const listedParts: readonly ListedPart[] = list.parts
