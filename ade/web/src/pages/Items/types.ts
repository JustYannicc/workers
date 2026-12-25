/**
 * What a worker answers for the two pages, version 1. Any worker may offer
 * `<worker>::items::sources`, `list`, `read`, `files`, `file`, `choices` and
 * the event `on-change`; a page finds them by these names and knows no worker
 * by its own. A field a service doesn't have is left out, never filled in.
 */

export type ItemKind = 'pull_request' | 'issue'
export type StateCategory = 'open' | 'draft' | 'merged' | 'closed'

/** `id` is what a filter or a write takes. */
export interface Person {
  id: string
  name: string
  avatar_url?: string | null
}

export interface ItemLabel {
  name: string
  /** `#rrggbb`. */
  color?: string | null
}

/** `total` is `passed + failed + running`; `waiting` is never added up. */
export interface CheckCounts {
  total: number
  passed: number
  failed: number
  running: number
  waiting?: number | null
}

export interface Item {
  /** `kind:host/scope#key`, in lower case. */
  id: string
  kind: ItemKind
  provider: string
  host: string
  scope: string
  key: string
  /** `#12`, `!12`, `SHOP-7`. */
  label: string
  url: string
  title: string
  /** `name` is the service's own word for it. */
  state: { category: StateCategory; name?: string | null }
  created_at: string
  updated_at: string
  account?: string | null
  author?: Person | null
  assignees?: Person[] | null
  comments?: number | null
  labels?: ItemLabel[] | null
  checks?: CheckCounts | null
  stack?: { id: string; size: number; position?: number | null } | null
  branch?: {
    head: string
    base: string
    head_sha: string
    base_sha?: string | null
    fork?: boolean | null
  } | null
  review?: {
    state: 'approved' | 'changes_requested' | 'waiting' | 'none'
    left?: number | null
    wants_me?: boolean | null
  } | null
  merge?: {
    state: 'ready' | 'conflict' | 'waiting' | 'blocked' | 'unknown'
    name?: string | null
  } | null
  size?: { additions: number; deletions: number; files: number } | null
  private?: boolean | null
  fields?: { name: string; value: string }[] | null
}

export type ProblemCode =
  | 'not_signed_in'
  | 'forbidden'
  | 'missing_scope'
  | 'saml'
  | 'not_found'
  | 'rate_limited'
  | 'unavailable'
  | 'timeout'
  | 'unsupported'
  | 'invalid'

export interface Problem {
  code: ProblemCode
  /** A sentence for a person. */
  message: string
  source?: string | null
  place?: string | null
  account?: string | null
  /** When it can go on. */
  retry_at?: string | null
  sign_in_url?: string | null
}

/** Why, and since when, an answer is an older one. */
export interface Late {
  since: string
  problem: Problem
}

export type StateFilter = 'open' | 'closed' | 'merged' | 'all'
export type Mine = 'author' | 'review' | 'assignee' | 'any'
export type Sort = 'updated' | 'created' | 'oldest'

export interface ItemFilters {
  author?: string
  assignee?: string
  reviewer?: string
  labels?: string[]
  not_labels?: string[]
  draft?: boolean
  review?: NonNullable<Item['review']>['state']
  checks?: 'passed' | 'failed' | 'running'
}

/** An account on a host. */
export interface Source {
  id: string
  provider: string
  name: string
  host: string
  account?: string | null
  kinds: ItemKind[]
  states: string[]
  /** The names of the filters it can apply. */
  filters: string[]
  sorts: string[]
  views?: { id: string; name: string }[] | null
  problem?: Problem | null
}

export interface ListRequest {
  kind: ItemKind
  sources?: string[]
  places?: string[]
  mine?: Mine
  state?: StateFilter
  filters?: ItemFilters
  search?: string
  view?: string
  sort?: Sort
  cursor?: string
  limit?: number
  fresh?: boolean
}

export interface ListAnswer {
  items: Item[]
  next?: string | null
  total?: number | null
  problems: Problem[]
  unsupported?: string[] | null
  read_at: string
  late?: Late | null
  refresh_after_ms: number
}

export interface ItemText {
  markup: string
  value: string
  /** What a relative link starts from. */
  base_url?: string | null
  /** Only the start of a very long one. */
  cut?: boolean | null
}

export interface Need {
  field: string
  name: string
  required: boolean
  values?: string[] | null
}

/** What this account can do now. What isn't listed can't be done. */
export interface ItemAction {
  action: string
  function_id: string
  /** The fixed part of the function's input. */
  input: Record<string, unknown>
  /** The person is asked first, and only for what they saw. */
  asks: boolean
  blocked?: { why: string; name?: string | null } | null
  choices?: { id: string; name: string; needs?: Need[] | null }[] | null
  needs?: Need[] | null
}

/** The lines a thread is about. */
export interface OnLines {
  path: string
  old_line?: number | null
  new_line?: number | null
  start_line?: number | null
  outdated?: boolean | null
  head_sha: string
}

export interface TalkReply {
  id: string
  at: string
  who?: Person | null
  body?: ItemText | null
  hidden?: string | null
  can?: ItemAction[] | null
}

/** One entry of the conversation. Its order is the service's: never sort it. */
export interface Talk {
  id: string
  at: string
  kind: 'comment' | 'review' | 'event' | 'thread' | 'commit'
  who?: Person | null
  body?: ItemText | null
  /** What happened, or how a review ended. */
  name?: string | null
  hidden?: string | null
  on?: OnLines | null
  resolved?: boolean | null
  replies?: TalkReply[] | null
  more?: number | null
  can?: ItemAction[] | null
}

export type CheckState = 'passed' | 'failed' | 'running' | 'waiting' | 'skipped'

export interface Check {
  id: string
  name: string
  group?: string | null
  state: CheckState
  name_of_state?: string | null
  optional?: boolean | null
  required?: boolean | null
  url?: string | null
}

export interface TiedItem {
  relation:
    | 'closes'
    | 'closed_by'
    | 'blocks'
    | 'blocked_by'
    | 'parent'
    | 'child'
    | 'relates'
  item: Pick<Item, 'id' | 'label' | 'url' | 'title'> & Partial<Item>
}

export interface ItemAnswer {
  item: Item
  body: ItemText
  talk: Talk[]
  /** Send it back as `before` for the part before this one. */
  earlier?: string | null
  checks?: Check[] | null
  approvals?:
    | { name?: string | null; needed?: number | null; by: Person[] }[]
    | null
  reviewers?: { who: Person; state?: string | null }[] | null
  ties?: TiedItem[] | null
  can: ItemAction[]
  /** What is missing, by name. */
  unread: string[]
  /** How many threads are missing. */
  more?: number | null
  milestone?: { id: string; title: string } | null
  problems: Problem[]
  read_at: string
  late?: Late | null
  refresh_after_ms: number
}

export interface ChangedFile {
  path: string
  /** Its name before, when it moved. */
  was?: string | null
  status: 'added' | 'removed' | 'modified' | 'renamed' | 'copied' | 'changed'
  additions: number
  deletions: number
  patch?: string | null
  /** Why there is no patch: `none`, `too_big`. */
  no_patch?: string | null
  viewed?: boolean | null
  /** It was ticked, and changed afterwards. */
  changed_since?: boolean | null
  open_threads?: number | null
  can?: ItemAction[] | null
}

export interface FilesAnswer {
  head_sha: string
  files: ChangedFile[]
  total: number
  next?: string | null
  threads: Talk[]
  more?: number | null
  problems: Problem[]
  read_at: string
  late?: Late | null
  refresh_after_ms: number
}

export interface ItemsChanged {
  event_id: string
  at: string
  items: string[]
  places: { host: string; scope: string }[]
  by: 'worker' | 'service'
}

/** A row, and the worker it came from. */
export interface ItemRow extends Item {
  worker: string
}
