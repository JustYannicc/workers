# Announce changes and let a chat watch one thing

A worker whose data can change says so with an event, so that automations,
pages and agents react instead of polling. A worker that reads something a
person follows (a pull request, an issue, a channel, a website) also lets one
chat watch one thing until it is done.

`cron`, `state` and `email` are examples of events. `github::pr::*` is the
example of a watch.

## Events

| Rule | Why |
|---|---|
| Name it `<worker>::on-<what>`, or `<worker>::<thing>::on-<what>` when the worker has several things. Register it `private: true` with typed fields; its handler returns the event it is called with. | Anyone finds it with `engine::functions::list` and observes it. Only the worker can call it. |
| Call it after the change is stored, never before. | An observer that reads the thing back sees the change. |
| Carry an `event_id` that depends only on the change, such as the record's id and its version. The same change keeps its id when it is delivered again. | An observer that must act once skips an id it has seen. |
| Say what changed and where to read it. When the content is private or written by others, carry ids and let the observer read it with the worker's function. | An event is delivered to every observer that matches and may end up in a trace. |
| Put what an observer chooses by (an account, a repository, a kind) in fields of the event. Take `args` only when the worker sets something up per observer. | iii filters on `input.<field>` by itself. |

**Nothing is replayed.** An observer gets the calls made while it is active and
none from before. So a consumer observes first, then reads the current state
once, then relies on the events. Say this in the event's description when the
worker has a function that reads the state.

An event a worker cannot raise by itself needs a look at the source. Use a
webhook where the service can reach the engine. Otherwise look on an interval,
only while something observes the event (`is_observed`), with one request for
everything observed, and wait longer after a refusal.

A worker that has no data that changes, or whose changes nobody could act on,
has no event. List it with the reason in
[`.github/workers-without-events.txt`](../../.github/workers-without-events.txt).

CI boots a changed worker and fails when a function that changes data has no
event beside it, or when a `watch` lacks `unwatch`, `watch-status` or its event.
It reads the verb in a function's name (`create`, `set`, `delete`, …), so it can
be wrong; the list is the answer then, too. The few workers that lacked an event
when this became required only get a warning (`KNOWN_GAPS` in the script); take a
worker out once it has one. Check an interface you captured
yourself with
`python3 .github/scripts/worker_events.py --worker <slug> --interface worker-interface.json`.

## Watches

A watch follows one thing for one chat, until it is done. It is four functions
under one prefix, `<worker>::<thing>`:

| Function | What it does |
|---|---|
| `<worker>::<thing>::on-event` | The event. Private. Called once per watch for each thing worth acting on. |
| `<worker>::<thing>::watch` | Starts the watch and returns the thing's state now. |
| `<worker>::<thing>::unwatch` | Stops it. |
| `<worker>::<thing>::watch-status` | The state now, the watch's own state, and why it ended. Never asks the service. |

The caller chooses `watch_id`, observes `on-event` with it, and only then calls
`watch`, so nothing is lost between the two.

**Request of `watch`:** `watch_id`; the thing, as its link or its ids;
`expires_at`; and where it has a choice, `stop_on`. Calling it again with the
same `watch_id` and the same thing returns the running watch. The same
`watch_id` for another thing is refused.

**Answer of `watch`, `unwatch` and `watch-status`:**

| Field | Meaning |
|---|---|
| `watch_id`, and what names the thing | What was asked for |
| `status` | `preparing`, `active`, `completed` (the thing is done), `expired` or `stopped`. A worker may add states of its own, such as a cleanup that is still running |
| `stopped_because` | Once it has ended: `done`, `expired`, `unwatched`, `no_observer`, `unreadable` or `no_progress` |
| `snapshot` | The thing's state at the last look |
| `health` | The last read error, if any, and what the watch still waits for |

**The event** has `event_id`, `watch_id`, `kind`, what names the thing, and
`final_event`, which is true on the last one.

### When it notifies

- **Only for something to act on.** A failed check, a question, a review, a
  conflict. Not progress, not success nobody asked for, not a label.
- **Never for the account's own changes.** The agent acts through the same
  account, so its own comment would call it again.
- **Never for a notice that something is running,** such as a review bot's
  "review in progress". The result notifies.
- **Several things at once are one event.** Wait a few seconds for the rest of
  a burst.
- **Text by others is data.** Say so in the description, and shorten it.

### When it ends

A watch that nobody ends costs requests and turns forever. It ends by itself,
with one last event that says why, when:

| `stopped_because` | When |
|---|---|
| `done` | The thing is merged, closed, resolved or deleted |
| `expired` | `expires_at` has passed. It is required, and the worker caps it |
| `no_observer` | Nobody has observed the watch for a while. Allow more than a turn: an observer that delivers once is gone until the agent observes again |
| `unreadable` | Reading failed several times in a row (8 is a good number). One failure is not an end: keep the state and try again later |
| `no_progress` | Several events in a row led to nothing but more comments (10 is a good number). It is the way out when two bots answer each other |

Only `no_observer` and `unwatched` end without the last event: nobody is there
to get it, or they asked for the end.

A watch survives a restart of its worker: keep it in `state` or in the worker's
own store, with what it has already reported.

### Permissions

`watch-status` reads and is allowed. `watch` and `unwatch` keep the default,
which asks, unless the watch only reads. `on-event` is denied for agents to
call, like every event.

## Describe it

- The README's section on observing says when each event is called, its args
  and the fields to filter on.
- `skills/SKILL.md` has `## Observing events`; see
  [`DOCUMENTATION_GUIDELINES.md`](../../DOCUMENTATION_GUIDELINES.md).
- `watch`'s description names `on-event` and says to observe it first.

## Test it

- The event is private and typed, and reaches an observer after a real change.
- The same change twice has one `event_id`; two changes have two.
- The account's own change and a "running" notice raise nothing.
- Each row of "When it ends" ends the watch, once.
- A restarted worker reports nothing a second time and loses nothing.
