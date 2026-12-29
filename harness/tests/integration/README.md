# Harness integration E2E

Deterministic public-path regression tests for the harness. Each scenario
boots a fresh isolated stack with the latest published `iii@rc` engine and the real queue,
session-manager, context-manager, iii-directory, state, database, and harness
workers. Only the `router::*` model boundary is replaced by a strict scripted
worker.

No provider key or network access is required.

## Scenarios

| id | slug | driver | coverage |
|---|---|---|---|
| INT-001 | `streamed-text` | direct | streamed text reaches durable completion |
| INT-002 | `exactly-once-function` | direct | a native function executes exactly once |
| INT-003 | `reseed-parked-message` | direct | a message parked during a turn's failing final step is delivered by a harness-reseeded turn |
| INT-005 | `direct-spawn-leaf-pipeline` | direct | the parent-owned control plane end to end: a barrier-gated observer, a directly spawned leaf writing the state medium, one notification with the aggregate, and the successful leaf's failures-only report stays silent |
| INT-006 | `state-worker-sidecar` | direct | a state-key observer fires through the standalone state worker with its metadata sidecar (probe-hook driven) |
| INT-010 | `crash-recovery-507` | direct | SIGKILL and restart the engine while a controlled function is in flight, with `context::assemble` held out during boot; the side effect runs once, the interrupted call closes, and the turn completes |
| INT-011 | `stop-cancel-cascade` | direct | stopping a running root turn cancels the root and spawned children while retaining a queued message |
| INT-012 | `queued-message-edit-unqueue` | direct | edit one queued message in place and unqueue another while the first turn is streaming; only the edited and untouched rows drain in order |
| INT-013 | `timer-observer` | direct | a one-shot `harness::on-timer` observer parks the session and notifies it exactly once on the deadline |
| INT-014 | `database-row-observer` | direct | a `database::on-row-changed` observer notifies the owner through the same generic delivery path the state medium uses |
| INT-015 | `leaf-denied-control-plane` | direct | a spawned child without the orchestrator grant observes for itself but is refused a call target and spawning, and is not offered the spawn function; once its own observer's notification ends it, the parent is notified by the child's report |
| INT-016 | `standing-observer-delivery` | direct | a standing observer that notifies delivers every fire as a notification AND an observer_fired record on distinct entry ids (the burst-loss regression: shared notification/record ids let session-manager's entry-id idempotence swallow one append per fire) |
| INT-017 | `observer-expiry-notice` | direct | a parked session's observer whose lifecycle deadline passes without firing notifies its owner with the expiry notice |
| INT-018 | `spawn-reuse-guard` | direct | an in-turn spawn into an existing session owned by another parent is refused naming the owner (no hijack turn ever starts); re-spawning its own child appends the new task to the retained transcript and reports `reused: true`; the parent is notified by the child's report after each child turn, two distinct notifications |
| INT-019 | `condition-failure-notice` | direct | a binding whose condition ERRORS on a fire notifies its owner with an actionable `[notification]` (once per binding) instead of starving silently; the skip record still lands and the observer stays active |
| INT-020 | `child-discovery-granted` | direct | a child narrowed to its work functions can still dispatch the mandatory `engine::functions::list`/`::info` round (the discovery union); its native toolset stays the work functions plus the harness-owned `harness::todo` |
| INT-021 | `router-midstream-terminal-error` | direct | partial content and keepalive noise followed by one permanent router error preserve the partial, fail exactly once, and leave no pending work |
| INT-022 | `idempotency-key-collision` | direct | distinct idempotency keys whose punctuation previously collapsed retain two durable user messages and turns |
| INT-023 | `function-call-id-collision` | direct | distinct function-call ids whose punctuation previously collapsed retain both executed function results |
| INT-024 | `truncated-function-call-stream` | direct | a provider stream cut inside function-call arguments keeps the partial text, never executes the degraded call, resumes once, runs the re-issued call exactly once, and a follow-up on the same session is answered without a restart |
| INT-025 | `function-contract-reuse` | direct | a repeated `engine::functions::info` call still executes and retains exact details while its unchanged model-facing contract reuses the full earlier result |
| INT-026 | `agent-identity` | direct | a send naming `options.agent` runs as the directory profile (the profile body IS the prompt, nothing built-in underneath) and a spawn with `agent: coder` seeds the child with the prompt resolved through `extends`; the parent is notified by the child's report |
| INT-027 | `agent-preloaded-functions` | direct | a profile's `functions:` (its own plus its parent's through `extends`, root-first, once each) render as a `<preloaded_functions>` block of live contracts in the frozen system prompt, after the identity; an id the engine does not know is named as unavailable instead of failing the session |
| INT-028 | `agent-preloaded-skills` | direct | a profile's `skills:` (its own plus its parent's through `extends`, root-first, once each) are PRELOADED: each skill's body from the real directory is frozen as a `<skill id>` section of a `<preloaded_skills>` block after the identity; an id the directory cannot serve is named as unavailable, and an undeclared skill gets no block (the profile never narrows the skills index) |
| INT-029 | `provider-startup-timeout` | direct | a transient startup timeout after a function call retries with the same model input and completes with the function executed once |
| INT-030 | `oversized-function-result` | direct | a function result over the capture-time byte cap (`max_result_bytes`) reaches the model as an elision marker and the turn completes with the stack still connected |
| INT-031 | `agent-shared-prompt-prefix` | direct | two sessions running as the same directory profile (a send and a spawned peer) send the router byte-identical `system_sections[0]` and `cache_intent.surface_digest`, differ only in the per-session tail, and keep the flat `system_prompt` equal to the sections joined; the parent is notified by the peer's report |
| INT-032 | `repeated-failed-call-breaker` | direct | after a function fails twice with the identical error (same function and arguments), the third identical call is answered locally with `is_error` and `details.error: "repeated_failure"`; the target runs exactly twice and the turn completes |
| INT-033 | `call-argument-reconciliation` | direct | a call whose arguments carry stringified JSON the schema rejects (`"true"`, `"5"`) is repaired before dispatch: the target receives typed values, the call succeeds first time, and the result notes the repair (MOT-4847) |
| INT-034 | `call-argument-diagnosis` | direct | a malformed call the harness cannot repair (`"many"` for an integer) runs and fails; the result names the violating field from the schema, and a valid retry that fails the same way gets no diagnosis (MOT-4847) |
| INT-035 | `compaction-anchor` | direct | a `compaction` record whose `tail_start_entry_id` is not on the path anchors the next turn on the whole path under its summary instead of an empty context; a `null` boundary opens the window after the record; the snapshot reports `compacted` |
| INT-036 | `binding-prefix-append-only` | direct | across two function calls, a queued steer, and a second turn that moves the working directory, every router request extends the session's previous one: `system_prompt`, `system_sections`, `tools` and every earlier message unchanged, so thinking bound to the prefix survives (MOT-4845); each assistant entry's `origin.req` is the digest of the request the router received, and its `origin.root` the folder its step worked in |
| INT-037 | `ask-ends-turn` | direct | a valid `harness::ask` is answered by the turn loop (`details.status: "awaiting_answer"`, the card's questions) and the turn completes without a second model call; the answer arrives later as the user's next message |
| INT-038 | `ask-bypasses-approval-hook` | direct | a `harness::hook::on-pre-call` observer that holds every call (`*`) is added after turn 1; turn 2's `harness::ask` never reaches it (zero hook invocations), nothing parks, the result is `awaiting_answer`, and the turn completes without another model call |
| INT-039 | `stop-held-call` | direct | `harness::stop` cancels a turn while its function call is still held, without waiting for the call to return; the call closes as a `cancelled` error |
| INT-040 | `call-argument-contract` | direct | through `agent_call`, a malformed call whose contract the model never fetched gets the compacted request schema in its diagnosis (no `engine::functions::info` step needed); after the model fetches the contract, the next diagnosis only points at it |
| INT-041 | `stop-parked-quiet-deadline` | direct | a person's Stop (`quiet_deadlines`) on a parked session: its observer's deadline starts no turn and the exchange ends `terminal: true` |
| INT-042 | `stop-parked-next-notification` | direct | an agent's stop on a parked session leaves it to end on its next notification, the deadline notice included |
| INT-043 | `harness-crash-recovery` | direct | SIGKILL the harness while a controlled function is in flight and start a new harness process; the queue delivers the interrupted step again, the call closes as `interrupted`, and the turn completes inside the orphan redrive window |
| INT-044 | `provider-recovery-exhausted` | direct | A stream breaks after partial output, then every reconnect fails before any output. The turn keeps the partial result and reports exhaustion after three retries. |
| INT-046 | `side-chat-same-prefix` | direct | after the conversation's turn, the probe opens a side chat at its reply (`harness::side-chat::open`) and sends in it; the side chat's first router request carries the conversation's system prompt (its frozen runtime context included), system sections and tools, its history starts with the conversation's, and nothing reaches the conversation |
| INT-047 | `ask-open-answer` | direct | an ask remains listed and observable while steering continues the turn; a later operator answer arrives once, agent answers remain denied, and status/completion expose `open_asks` |
| INT-048 | `account-usage-limit-retry` | direct | a stand-in `tmux::accounts::list` offers two Claude Code accounts and a setup call creates a project over the send's folder pinned to the second; the conversation joins it, its turn carries `provider_options.claude-code.account` of the pinned account, and the router answers `rate_limited` with `error_details.usage_limit`. The turn fails once with `llm.usage_limit` naming the account and no resume; after `session::patch-meta` names the other account, `harness::retry` runs the turn on it with no second user message, and the verbose status shows `account {id, source: "session"}` Between the failure and the retry `session::get` answers `status_failure` with the code and the reset. |
| INT-049 | `autocompact-turn-end` | direct | a setup call turns autocompact on at its 20k floor (`harness::chat-settings::set`); after three turns, the last billing 24,000 input tokens, the turn compacts before it completes: context-manager summarises the first exchange through the router (a scripted summariser generation with no request id) and keeps the last two turns, and the transcript holds the start notice "Auto-compacting at 20k…", one `compaction` record with `trigger: "auto"`, `threshold_tokens`, the global `rule` and `context_before`/`context_after` after it; the status snapshot keeps `autocompact {setting_tokens, effective_tokens, rule}` |
| INT-050 | `agent-functions-policy` | direct | a send running as a profile whose `functions_policy` allows only `state::get` is clamped to it although the send itself allows everything (`allow: ["*"]`, what a workflow node sends): `state::set` comes back denied by policy and `state::get` still runs |
| INT-051 | `cross-session-isolation` | direct | the session observes a plain controlled function with a standing binding; a setup call stores a stranger session's turn record, and after the observe turn the probe calls the function through `harness::function::call` for the stranger, then for the session: only the session's own call notifies it, once (one notification, one `observer_fired` record) |
| INT-052 | `child-report-notifies-parent` | direct | a parent that spawns a reply-only child parks on its report; the child's end notifies it once with `[notification] child Reader finished: …` and its final reply, through one engine activation of the report observer on `harness::child-report` stamped for the parent and one retiring `observer_fired` record |
| INT-053 | `child-failure-notifies-barrier-parent` | direct | a parent that observed for itself before spawning gets a failures-only report: the child's failure notifies it with `[notification] child ended: … status=failed`, it stays parked on its own observer, and that observer's notification ends the run |
| INT-054 | `stop-parent-waiting-on-child` | direct | a person's Stop (`quiet_deadlines`) on a parent parked on its child's report cancels the child, which never reports, and closes the parent at once: `cancelled`, no notification, no new turn |
| INT-055 | `observer-after-spawn-silences-report` | direct | a parent that spawns first and then observes once for itself in the same turn switches the child's report to failures-only: the child succeeds and writes the key, and the parent's own observer is its one notification, never `[notification] child … finished` |
| INT-056 | `todo-write-update-status` | direct | `harness::todo` is offered although the allow list names only a recorder; a list with an open item goes on to the next step, a second call replaces it (the label's newline folded into one line), and `harness::status` returns the second list as `todo` with an integer `updated_at_ms` |
| INT-057 | `todo-ends-turn` | direct | a `harness::todo` list with no open item, beside reply text, is answered by the turn loop and ends the turn on the reply with one model call; `harness::status` holds the closed list |
| INT-058 | `todo-after-compaction` | direct | after a `compaction` record with a `null` boundary summarised the todo call away, the next step gets the stored open list once as a user-role notice after the new message (one `model_notice` with `kind: "todo"`); the following turn still holds that notice and is not told again |
| INT-059 | `todo-deny-removes-tool` | direct | a send that denies `harness::todo` is not offered it, its policy line ends "Deny-listed on top: harness::todo.", and a forged call is refused with `details.error: "policy_denied"` and stores no list |
| INT-060 | `schedule-in-other-harness` | direct | a schedule with `target.agent.harness` runs an agent of a stand-in harness through the real cron and harness: its run is `ok` and its chat `cron-<id>-<harness>` holds the prompt and the reply; after `harness::switch` moved the chat, the next run is refused with `harness_mismatch` and goes on in the harness it moved to; a turn that fails there fails its run with its reason; a prompt still queued behind a held turn at the run's `timeout_ms` is taken back, the run says it was not started, and it never reaches the stand-in, also after the held turn ended |
| INT-063 | `ask-keep-working` | direct | a `harness::ask` with `keep_working` goes on to the next generation, which is held while the person answers; the generation after it reads the answer in the same turn. That turn asks again and ends with the question open: the session reads `awaiting answer`, and the second answer starts one new turn |
| INT-064 | `ask-secret-unavailable` | direct | with no `secrets` worker, `harness::ask::secret` opens no card: a call that carries a value of its own is refused without repeating it, a proper one is refused with the words that a secret cannot be asked for here nor in the chat; the turn goes on, and no question is open |
| INT-065 | `ask-without-entry` | direct | the conversation holds a question as an older harness recorded it, with no stored entry; of two answers sent at once one is delivered as the next message and the other is refused |
| INT-078 | `hook-refuses-other-harness` | direct | an `on-pre-call` hook with `harnesses: ["stand-in-code"]`: that stand-in's worker reports a `git push` (`harness::hook::report`), the hook is asked with the chat's own harness, session, turn and call and refuses it, so the answer is `decision: "deny"` with the hook's reason; the same report from `stand-in-review`, which the hook does not name, answers `observed: false` and asks nobody |
| INT-102 | `linked-items-own-chat` | direct | an agent whose calls all name another chat links, unlinks and reads only its own (`harness::link`, `unlink`, `links`), as `agent` although it claims `manual`; `harness::linked-chats` finds both chats of an issue through the real session worker, and the other chat's link stays |
| INT-067 | `merge-fork` | direct | after the chat's turn the probe forks it at the reply, adds a message to the fork and merges it back (`harness::merge-fork`), adds two more and merges again, then merges with nothing new, which is refused with `nothing_new`. Then the fork goes back to between those two (`session::set-active-leaf`), gets another message there and is merged. The source holds three `fork-merged` notices, each with just what it did not have yet, and the next turn's request reads all three before the new message |
| INT-066 | `stop-while-preparing` | direct | a pre-turn hook holds the turn before the model is asked: `harness::stop` answers and the turn ends as cancelled while the hook is still held; after a SIGKILL and a new harness process the turn stays stopped, and the next message gets the only model call |
| INT-110 | `agent-send-names-its-chat` | direct | with the real session-manager between them: the agent of a second chat calls `harness::send` to the run's chat, and `session::messages` returns that message with `sender {kind: "session", session_id, title}` of the calling chat, while the run's own send, from outside any chat, has no `sender`; the model reads both as plain user messages |
| INT-070 | `acp-side-chat` | direct | with the real acp-client beside the stack and the runner's own scripted agent behind it (`harness-integration acp-agent`): the probe talks to the agent, picks its mode `auto` and asks in a side chat (`harness::side-chat::open`); the agent, which answers with what it got, runs the side chat in `auto` with the conversation's messages in its prompt, and nothing reaches the conversation |
| INT-111 | `stopped-child-notifies-parent` | direct | a `harness::stop` on a child alone, from outside any chat, while its parent is parked on its report: the parent is notified once with `[notification] child ended: … status=cancelled … was stopped and did not finish its task`, through one engine activation, and goes on in a turn of its own; the child's answer reaches no one |
| INT-075 | `usage-limit-carries-on` | direct | the scripted provider fails the first turn at a usage limit that ends 20 s after it was served, the setting `limits.carry_on` is switched on, and `probe::restart-harness` kills the harness while the conversation waits; the new process runs the failed answer again by itself, once and not before the limit is over, with one user message in the transcript |
| INT-071 | `fork-goes-on` | direct | after the chat's turn the probe types a draft in it, forks it with words for the copy (`harness::fork`), asks for the same fork again and sends in the copy. The copy holds the messages and its words, the same key makes no second copy, its first router request carries the original's system prompt, system sections, tools and history, and the original keeps its entries and its draft |
| INT-061 | `linked-items-refresh` | direct | the agent links an item of a worker whose `<provider>::linked-items::read` is the controlled function; it is asked after the link and again after the turn's end (the last generation is held until the first call), and `harness::links` has the title, state, checks and stack it answered |
| INT-062 | `linked-items-created` | direct | the agent runs `gh pr create` through a stand-in `shell::exec`; the harness hears of the result from the real session worker, finds the command in the transcript and links the printed pull request, as `created`, while the turn still runs (its last generation is held until the chat's metadata has the link) |
| INT-068 | `linked-items-branch` | direct | the real shell worker (`ide`) makes a git checkout with one commit and a remote whose address has a sign-in; after the turn the session's metadata has `git` (branch, commit, host and repository), and the pull request that a stand-in `github::linked-items::find` has at that commit is linked as `branch` |
| INT-069 | `linked-items-told` | direct | the agent links two items that two stand-in readers say the same of, and may call only one of the readers; once both items have a state, its own `harness::links` result has title and state of that one and only the name of the other, while the same call from outside a turn has both. No approval gate runs in the stack, so the agent's functions alone decide |
| INT-081 | `linked-items-shell` | direct | the real shell worker (`ide`) runs a stand-in `gh` from its PATH: the pull requests it opens in a `shell::exec` and in a `shell::exec_bg` job, once `shell::status` says that it ended, are linked as `created`; two scripts in which `gh` fails after a `cat` that shows another pull request, one with an exit code and one that hides it, link nothing |
| INT-072 | `pre-subagent-appends-task` | direct | a `harness::hook::on-pre-subagent` observer answers a spawn with `mutations.append_task`: it is asked once, with the task and the parent's session, and the sub-agent's first request holds the task with the added text |
| INT-073 | `pre-subagent-denies-spawn` | direct | the same hook answers `deny`: the session the spawn names never exists, and the parent's model reads the reason as the call's error |
| INT-074 | `post-call-batch-appends-message` | direct | a `harness::hook::on-post-call-batch` observer is asked once for a reply with two calls, with both of them, and the message it adds stands after both results in the next request |
| INT-076 | `post-model-switch-hears-of-switch` | direct | a `harness::hook::on-post-model-switch` observer hears once of a second turn on another model, with both models and the new turn's id, and that turn's request names the new model |
| INT-077 | `pre-model-switch-denies-send` | direct | a `harness::hook::on-pre-model-switch` observer answers `deny`: a send that names another model after the first turn is refused with `model_switch_refused` and the hook's reason, the hook is asked once with both models, and no turn, message or model request follows |
| INT-083 | `chat-account-limits` | direct | a stand-in `tmux::accounts::list` offers two Claude Code accounts with a reading each; after the chat's one turn on the global one, `harness::accounts::list { session_id }` names it as `chat { family, account_id }`, beside both readings; after `harness::accounts::pin` it names the other, and after another pin the first again. A session nobody knows is `chat: null` |
| INT-103 | `held-queue-after-restart` | direct | a person's message with `options.hold_on_restart` waits behind a function call when the harness gets SIGKILL; the turn the new process goes on with ends without it, `harness::status` lists it as `held`, and only `harness::resume_queued` puts it in the chat and starts the turn that answers it |
| INT-079 | `attachment-names` | direct | a message's file tokens reach the router as the files' names, and each picture right behind its own note, whatever order the blocks came in; a later mention keeps the token beside the name, and every request extends the one before it; after a compaction the kept turn is sent as it was, and the files only the summary has keep their names |
| INT-080 | `compaction-keeps-question` | direct | a forced compaction keeps the last question although the harness logged a notice right after it: only the turn before is summarised, and the next request has the question, the notice and the answer as they were sent |
| INT-092 | `switched-off` | direct | with a skill and an MCP server switched off in the Chat settings (a setup call), the turn that follows can't load the skill nor call the server's function, and a queued call that would switch the server on again is refused as the person's; a skill and a server that are on still answer, and the skills list in the prompt has only the skill that is on |
| INT-084 | `provider-refused-picture` | direct | a function returns a damaged picture and the provider refuses the next request over it: the same step goes out again with a marker in the picture's place, the turn completes, one notice says a picture was left out, and the transcript keeps the picture |
| INT-089 | `waiting-list` | direct | with the real `ide` worker beside the stack: `harness::waiting::list` names a command of the chat, and `harness::on-waiting-changed` rings when it ends by itself, when a Stop ends it (its job then says a person did), when it opens a port and becomes a server, and when that is stopped; the scenario reads the list again only when it rings |
| INT-091 | `snoozed-wakes` | direct | the conversation is put to sleep with the real `session::snooze` (no `until`) while the model's only answer is held at a gate; the answer is a `harness::ask`, and the harness ends the snooze through `session::unsnooze`: the second `session::on-meta-updated` has no `metadata.snoozed`, and the question is still open |
| INT-100 | `snooze-ends` | direct | the conversation is snoozed for two seconds with the real `session::snooze`, and nobody calls anything after that: `session::on-meta-updated` comes once more by itself, with `until` as it was and `snoozed.woke_at` at or after it |
| INT-085 | `background-summary` | direct | a setup call turns autocompact on at 20k and `compaction.background` on; the third turn's step bills 18,000 input tokens, so the summary is written beside the conversation, and the fourth's 24,200, so that summary becomes the `compaction` record (at the turn's end, or before the fifth step): one summariser request, no "Auto-compacting" notice, and the fifth request opens with the summary |
| INT-093 | `observer-settles` | direct | an observer of `state::on-changed` whose target is `harness::settle` settles the conversation it belongs to with the real `session::settle` (`session::on-settled-changed`, `by: "rule"`), whatever its event names, and no turn starts |
| INT-086 | `ask-answer-files` | direct | an answer with a file and a picture just under the 6 MiB limit crosses the engine and arrives as the blocks of one message; the question is listed after it with the picture's type and no bytes |
| INT-099 | `provider-wait-carries-on` | direct | a message sent with `options.carry_on` whose provider wants a new sign-in ends on a completion with `terminal: false`; `harness::status` and `harness::usage-limits::list` (`provider_waits`) say that it waits for one, and once `router::provider::on-changed` says that the provider is there, the failed answer runs again by itself, long before the next try is due, with one user message in the transcript |
| INT-082 | `quiet-schedule` | direct | a scheduled run of a stand-in harness that answers "Nothing to report." is quiet, but not while a sub-agent of its chat still works or when one ended during the run; a finding is never quiet, and a run whose time is up while its agent asks a person says that this is what it waited for |
| INT-088 | `quiet-schedule-own-agent` | direct | the same schedule in iii's own agent, with the scripted router: "Nothing to report." beside `harness::todo` is quiet, a finding is not, a run that asks the person with `harness::ask` fails at its `timeout_ms` and says that this is what it waited for, and the question it left open keeps no later run waiting |
| INT-090 | `schedule-waits-for-limit` | direct | the scripted provider fails a chat's turn at a usage limit that ends 20 s after it was served, and a schedule that fires every two seconds goes to that chat through the real cron and harness: while the limit holds, the schedule says that it waits and until when, and nothing is sent; one run starts once the limit is over, and the history has the times that passed as one `skipped` entry |
| INT-097 | `schedule-waits-for-sign-in` | direct | the provider refuses a scheduled run in a chat of its own with an expired sign-in: the schedule says that this run waits, and why; `cron::schedules::run` has the harness try again and answers with the same run, which ends well, and the chat has its prompt once; the next run waits too, and `cron::schedules::pause` ends it as failed, with nothing left to go on in its chat |
| INT-094 | `recording-to-the-model` | direct | a WAV file stored with `session::put-attachment` and sent by a person reaches a model that takes audio right behind its note, in that turn only: the next turn has the note alone, and after a stopped turn a new recording goes out and the stopped one keeps its note alone; the transcript says how each went and holds no byte of them |
| INT-095 | `recording-as-transcript` | direct | a model that takes no audio reads what a stand-in `voice::transcribe`, asked with `agreed: []`, wrote down: one call, one quoted block no word in it can close, and the next turn sends it unchanged |
| INT-096 | `recording-transcribed-elsewhere` | direct | the same stand-in names a backend that is not on this machine: its words reach neither the model nor the transcript, and the entry says `none` |
| INT-087 | `go-back` | direct | after two turns `harness::go-back` takes the chat to before the second message; the next turn's model request holds the first exchange and the new message only, and with the `went_back` entry's id the chat goes back to what it left, whole and without the new message |
| UI-001 | `console-streamed-text` | playground | a message sent by the Console streams to durable completion |
| UI-002 | `multi-turn-traces` | playground | a native function turn and a Console turn expose distinct traces and function-call events |
| UI-003 | `console-anthropic-messages-error` | playground | an Anthropic Messages permanent provider failure is shown and the chat recovers |
| UI-004 | `console-openai-chat-error` | playground | an OpenAI Chat Completions permanent provider failure is shown and the chat recovers |
| UI-005 | `console-openai-responses-error` | playground | an OpenAI Responses permanent provider failure is shown and the chat recovers |
| UI-007 | `console-side-chat` | playground | after the conversation's turn, the Console opens a side chat at its reply (`harness::side-chat::open`) and sends in it with no model or effort; the run waits for that second generation (`await_generations`). Its request carries the conversation's system prompt, system sections and tools, its history starts with the conversation's, nothing reaches the conversation, and the run makes exactly two model calls |
| UI-008 | `console-account-usage-limit` | playground | Playwright stands in for tmux (`tmux::accounts::list` and the rest, registered with iii-browser-sdk; the fixture has no stand-in of its own) with `personal` global, and a setup call creates the project `acme-web` over the send's folder, following the global. The turn runs on `personal` and the router answers its five-hour usage limit; the Console's limit card ("Continue in Work") writes `claude_account: default` and calls `harness::retry`, and the turn runs again on `default` with no second user message. `verify` is INT-048's |
| UI-009 | `console-fork` | playground | the Console sends the first message, forks the chat at the reply (`harness::fork`) and sends in the copy; the run waits for that second generation (`await_generations`). Its request carries the original's system prompt, system sections, tools and history, nothing reaches the original, and the run makes exactly two model calls |
| UI-080 | `console-waiting-row` | playground | with the real `ide` worker beside the stack, the Console shows a command of the chat at the end of the transcript, takes it away when it ends without being asked, and stops a command and a server from there (`ade/web/e2e/waiting-row.spec.ts`) |
| UI-010 | `console-fresh-session` | playground | after a turn, `/clear` in the Console and then a message: the transcript keeps both turns, and the second request holds the new message alone |
| UI-012 | `console-kept-over-a-reload` | playground | Playwright reloads the Console while it edits a queued message, while a file uploads and while a send has no answer: the first generation waits for `console-e2e::let-go`, which the spec registers; the edit goes to the model as it was last written, the unsent message is only back in the message box, and the one that arrived is not sent again |
| UI-081 | `console-several-models` | playground | with the real `ide` and `approval-gate` workers beside the stack, and a second scripted model: one question that the Console sends to both starts a chat for each, in a git worktree of its own, both from one commit and in the mode of the chat it was written in (the gate's own default is Full); in a folder without git none starts. Both chats are the Console's own, so the run's session gets no turn: Playwright's expectations are the only proof, and `playground-result.json` says `contract_failure` |
| UI-SEC-001 | `adversarial-content-rendering` | playground | hostile-looking user, model, function-argument, and function-result content remains inert across persistence, rendering, and reload |

Each fixture is defined end to end in its own `src/scenarios/*.rs` file with a
small typed DSL. The scenario keeps its send policy, router request matchers,
response behavior, controlled function, function history, and verification
visible at the call site. Builders compile directly to the runtime types; there
is no YAML, macro layer, inferred history, or generic authored-scenario
compiler.

Three builders add a worker: `acp_agent` starts the real acp-client, with the
scripted agent in `src/acp_agent.rs` as its only one, `shell` starts the real `ide` beside the stack, and
`approval_gate` the real `approval-gate`, whose mode for new chats is Full. A
scenario can offer more models than its own (`other_model`), and an answer can
belong to one of them (`Generation::by`). Three builders reach
outside the stack's workers. A stand-in function
(`stand_in_function`) is registered by the probe before the harness starts
and answers every call with a fixed value, standing in for a worker the stack
does not run (INT-048's `tmux::accounts::list`). A worker that one scenario
needs and most do without is started for that one alone (`worker`, INT-081's
`ide`), with the scenario's own shell scripts first on its PATH (`program`,
INT-081's `gh`). A setup call (`setup_call`)
runs once the harness is ready and before the send, and its response must
contain the expected subset (INT-048's `harness::projects::create`). An observer
can be set up at the same point (`setup_observe`, INT-066's hook). A
stand-in harness (`stand_in_harness`) is a worker with a connection of its own
that takes another harness's turns (INT-060, INT-078, INT-082). It works on each until a step
of `other_harness_steps` ends it, and reports a call its agent wants to make when one
says so; those steps run in order after the send, and
`verify` reads their answers in `run.control`. INT-090 and INT-097 take such steps
without a stand-in harness.

## Run the direct scenarios

```bash
make -C harness install-iii-rc
make -C harness integration-test III_BIN="$(command -v iii)"

# Select one direct scenario by id or slug.
make -C harness integration-test \
  III_BIN="$(command -v iii)" \
  INTEGRATION_SCENARIO=INT-001
```

CI downloads the latest release candidate through the official installer on
every run; it never builds the `iii` source. Local runs receive an installed
binary through `III_BIN` or `--engine-bin`.

Exit codes are:

- `0`: every selected scenario passed;
- `2`: contract failure or scenario timeout;
- `3`: setup, process, or runner error.

## Open an isolated Console playground

```bash
make -C harness integration-playground III_BIN=<path-to-pinned-iii>
```

The command builds and starts the production ADE worker together with the
isolated integration stack. It creates the scenario session and prints its
Console URL. For the default UI-001 scenario:

1. Open the printed URL.
2. Select the pre-created integration session.
3. Send `Return the console fixture phrase.` through the message composer.
4. Wait for `console fixture complete`.
5. Stop the command with Ctrl-C.

After a completed turn, shutdown collects evidence, grades the scenario, and
writes `playground-result.json`. Stopping before a turn completes is a
contract failure.

The underlying command accepts one scenario only:

```bash
harness-integration playground \
  --engine-bin <iii> \
  --harness-bin <harness> \
  --console-bin <ade> \
  --worker-bin queue=<queue> \
  --worker-bin session-manager=<session-manager> \
  --worker-bin context-manager=<context-manager> \
  --worker-bin cron=<cron> \
  --worker-bin iii-directory=<iii-directory> \
  --worker-bin state=<state> \
  --worker-bin database=<database> \
  --scenario console-streamed-text
```

UI-081 also needs `--worker-bin ide=<ide>` and
`--worker-bin approval-gate=<approval-gate>`.

`--ready-file <path>` optionally publishes an atomic JSON manifest for
Playwright. The manifest includes the engine and Console URLs, session,
scenario, model, message, controlled function ids, compiled direct send, and
result path. There is no separate start signal: Playwright either invokes the
compiled send through the SDK or submits through the Console UI.

UI-007 (`console-side-chat`) needs two stimuli. After the manifest's `send`
completes (reply `Five attempts cover the provider's usual outage window.`),
the Console opens a side chat of the manifest's session at that reply
(`harness::side-chat::open`: "Side chat" on the reply, or "+ New" in the
Related chats section) and sends `Why five attempts and not eight?` in it
through `harness::send` with no `model`, `provider` or effort option. The
scripted provider answers `Eight would outlast the delivery receipt's
expiry.` The run holds until that second generation was served, then takes
the shutdown and grades it.

## Validate fixtures

```bash
make -C harness integration-validate
cargo test --manifest-path harness/Cargo.toml -p harness-integration
cargo clippy --manifest-path harness/Cargo.toml \
  -p harness-integration --all-targets -- -D warnings
```

`validate --scenario all` checks every fixture. `run --scenario all` executes
all direct scenarios; UI-001 through UI-010, UI-012, UI-081 and UI-SEC-001 must use
`playground`. INT-003 produces
two terminal turns from one send: generation 1
steers a message into the running session (it parks durably) and then fails,
so the harness's failed finalize drains the parked row and reseeds a turn to
react to it. The failed route is deliberate — a park during a *completing*
terminal generation is always delivered earlier by the loop's steering check,
so only the failed finalize (which has no steering check) reaches the drain
deterministically from the public boundary; both finalize paths share the
drain-and-reseed under test. The fixture declares the per-turn statuses
(`failed`, then `completed`) and the floor enforces them positionally, along
with a single trace covering both turns (harness-seeded turns chain into the
originating send's trace).

The fixture tests pin:

- the streamed frame sequence and terminal response agreement;
- function-call and function-result history for INT-002;
- fault timing, held-response wiring, and restart deadlines for INT-010, INT-043, INT-066 and INT-103;
- the Console-specific system-prompt and `agent_call` tool matchers;
- serialization round trips and the authoritative `harness::send` schema.

## Runtime and evidence

The direct lifecycle is allocate → boot → observe → send → await → collect →
grade → teardown → report. Playground replaces send with an externally
initiated Console or SDK turn and waits for shutdown after completion.

- Harness readiness, completion, and trace stabilization are driven by iii
  observers. A bounded boot-only discovery barrier verifies the authoritative
  function surface because the engine does not replay its current
  registry to late subscribers.
- All RPCs and event waits use bounded monotonic deadlines.
- The observability worker captures every session trace with 100% sampling.
- Child processes run in dedicated process groups and teardown uses SIGTERM
  followed by SIGKILL within one hard cleanup budget.
- Router matching is explicit for all request fields.

Direct runs write `result.json`, `execution.json`, `teardown.json`, and
`stack.json` below `target/integration/<run-id>/`. Scenario evidence includes
the transcript, status, router calls, and complete session trace trees.
`traces.json` is the execution oracle for controlled functions and lifecycle
delivery. `result.json` is stable across runs because concrete run, session,
and turn ids are scrubbed from failure text; `execution.json` records the
SHA-256 of those exact result bytes.

Playground runs use `target/console-e2e/<run-id>/` and additionally write
`playground-ready.json` and `playground-result.json`. The result contains only
a compact trace summary; full spans remain in the scenario artifact. Passing
runs keep compact reports and remove heavyweight stack state.
