# Changelog

## Unreleased

### Changed

- **What notifies a conversation waits while session-manager is away.** Nobody can say then
  whether the conversation is archived, so deliveries, child reports and deadlines wait, up to
  100 events for each observer, and arrive late and in order. Before, they were tried once and
  could be lost. An observer with a `target` can still lose what comes meanwhile.

- **A conversation archived with `session::archive` is not notified any more.** The observers
  that notify it, its sub-agents and its side chats are paused 60 seconds after the archive;
  before, a cron tick or a watch went on starting turns there. `session::unarchive` within the
  60 seconds loses nothing (up to 100 events wait for each observer). Later it brings the same
  observers back, and a message says that what happened in between may not have arrived. Events
  lost with a restart of the harness are told once, too, and that message starts a turn unless
  the conversation was stopped. This needs a session-manager with
  `session::archived`; with an older one nothing is paused. Before you go back to an older
  harness, unarchive the conversations whose observers are paused (`harness::observers::list`
  shows them with `paused_at`), and wait until they were told about lost events.
  Conversations archived before this version are paused at the first start and come back the
  same way. An observer whose source refuses it at the return is removed, and the
  conversation is told. An exchange that waited on a paused observer ends as cancelled. `harness::observe`
  without a `target` is refused while the conversation is archived. Observers with a `target`
  go on. The Archive entry in the ADE's sidebar does none of this: it files the chat in that
  browser only.

- **A `hold` no hook point can keep is a failed hook.** Only `on-pre-call` and
  `on-post-call` can hold. Anywhere else the answer was read as `continue`; now
  it follows the observer's `on_error`, which denies at the points that gate
  something, `on-pre-turn`, `on-pre-generate` and `on-post-turn` included.

- **An agent's call to a tool that is only for its app's page is refused.** As MCP Apps hosts
  do, it is not just left out of the agent's lists: a tool whose metadata has `ui.visibility`
  without `model` isn't run as an agent's call, nor as an observer's target or condition. The
  registry is asked at that moment, and only about the functions of MCP servers.

- **A harness that declares `delegation` runs an agent's sub-agent**
  (chat-harnesses H32). It had to declare `permissions` too, which promises
  the functions of the rules screen; an ACP agent has none. A refusal names
  the harnesses that do run one, and asks the harness again first: an ACP
  agent declares it only once it was checked.

### Fixed

- **Linked items show how they stand now.** The harness asks the worker an item
  belongs to, `<provider>::linked-items::read`, for its title, state, checks and
  stack: after it was linked, after a turn of the chat ended, and when somebody
  opens the chat's context and the last reading is older than two minutes. Only
  what changed is stored. Any worker can offer that function. An item takes a
  `stack` `{ id, size, position? }`, also from `harness::link`. An agent is told
  title, state, checks and stack only when it could call that function itself
  without a person; the same goes for the state of a pull request in
  `harness::context-items` and `github::exec`.

- **A hook at a session's start.** `harness::hook::on-post-session-start` runs
  before the model is asked for the first time and may tell it something that
  stays in the conversation: the open tickets, the state of the build.

- **A pull request the agent opens is linked by itself.** From
  `github::pr::create` and its like on other services, and from `gh pr create`
  or `glab mr create` in a shell, of iii's agents, their sub-agents and other
  harnesses. It has `source: "created"`; one that was unlinked stays unlinked,
  and one that was only listed, viewed or mentioned is never linked. Nor is one
  that a script printed whose own create command may have failed. A link that
  can't be made is a warning in the log.
  `harness::context-items` calls the same ones `created`.

- **A chat has its branch, and the branch's pull requests are linked by
  themselves.** The session's metadata has `git`: the branch checked
  out in its folder, its commit, and the host and repository it is pushed to,
  read without the user and password that a remote's address may have.
  Workers that offer `<provider>::linked-items::find` are asked for its pull
  requests. An open one whose newest commit is the one in the folder is linked
  with `source: "branch"`, when no other chat works in that checkout.

- **A project from a repository's address, or from nothing.**
  `harness::projects::clone` has the `ide` worker clone a repository in the
  background. The project is there at once; `clone` in every answer says how far
  it is, and `harness::projects::on-changed` tells when it moves on.
  `stop-clone` and `retry-clone` end it and start it again, and deleting the
  project stops it. `harness::projects::create-new` makes a folder with a new
  repository and a first commit. Both go to the new Chat setting
  `projects_folder` (default: the home folder) unless told otherwise. No turn
  starts in a project before its repository is there: `clone_unfinished`, for
  every client, harness and sub-agent. They need an `ide` worker with
  `shell::repository::*`; without one they say so, and everything else works as
  before.

- **A project remembers the account its repository was cloned with**, as the
  `ide` worker names it, in the store alone; answers and events name only the
  worker and the repository's number, while it is cloned. A clone with an account that the
  `ide` worker has lost doesn't start again with this computer's login:
  `retry-clone` says `account_needed`, a screen of iii starts it for the person,
  and `retry-clone` takes that one with its `clone_id`.

- **A hook that decides what is shown of a reply.**
  `harness::hook::on-pre-message-shown` may hide or rewrite the text of a
  model's reply before anybody reads it, in every client. The model goes on
  from what it wrote. A watched conversation's replies appear finished, not
  word by word.

- **`on-pre-turn` gets the message.** Its input carries `prompt`, the messages
  the turn opens with (`entry_id`, `text`, `attachments?`, `origin?`), so a hook
  can decide by what was written and which files came with it. They are read only when an observer judges the session.
  A refused message stays in the transcript, so the next turn's hook is asked
  about it again, until a turn answers it or a compaction summarises it.

- **`harness::hooks::list` names the other events too.** Settings, skills,
  projects, a file or a worktree that changed, a question for the person and
  more, with the function to observe and whether a worker here announces it.

- **A hook that sets a folder up once.** `harness::hook::on-post-folder-opened`
  runs the first time a conversation works in a folder, a new git worktree
  included, and not again there: install the dependencies, copy a `.env`.

- **A hook before a sub-agent starts, and one that knows whose it is at the
  end.** `harness::hook::on-pre-subagent` may refuse a sub-agent or add to its
  task. `on-post-turn` now names the parent (`parent` if a turn spawned the
  sub-agent, `parent_session_id` if a direct spawn named one), so a validator
  can select iii's sub-agents and send one back to work.

- **A hook before a compaction.** `harness::hook::on-pre-compact` runs before
  `/compact`, `harness::compact` and autocompact at the end of a turn. It may
  stop the compaction (outcome `refused`, with the hook's reason) or say what
  the summary keeps. One inside a turn asks it too; at the model's limit, where
  the turn cannot go on without a summary, a refusal is ignored.

- **A hook before a slash command.** `harness::hook::on-pre-command` gets the
  name and the arguments of the command a message starts with, in iii and in
  another harness, and may refuse the send (`command_refused`): no `/init` in
  this project, say. Nothing of a refused message is stored.

- **A hook after a batch of calls.** `harness::hook::on-post-call-batch` runs
  once when every call of a model reply is done, before the model reads the
  results: lint once, not after each edit. It may tell the model something or
  end the turn, and `functions` globs select the batches.

- **An agent can show a message in full while its turn runs.** `harness::message
  { message }` stores up to 4000 characters of Markdown as an assistant entry of
  the calling chat, once per turn and text. Every turn whose policy permits it gets
  the tool; an approval gate with no rule for it holds the call. A sub-agent's
  report carries what it sent.

- **A stored result says whether hooks changed the call.** Its entry's
  `origin` carries `changed_by_hook {input, result}`, saved with the call when
  it is held and added to after the release. A hook that fails or times out
  counts as a change of both.

- **Two hooks for the agent's tasks.** `harness::hook::on-pre-task-create` and
  `on-pre-task-complete` run before `harness::todo` saves a list that adds or
  completes tasks, and may refuse it: run the tests before a task closes, say
  (with a `timeout_ms` that lets them finish). The agent reads the reason and
  the turn goes on, unless the same step submits its result or asks the person.

- **Hooks before and after a model switch.** `harness::hook::on-pre-model-switch`
  may refuse a send, or another task by `harness::spawn`, that would give an iii
  conversation another model (`model_switch_refused`), and
  `on-post-model-switch` hears of every new turn that took another one.
  When the conversation moved on before the hook could judge the switch, it
  keeps its model, and the answer names it in `model_kept`.

- **A sub-agent in another harness keeps its folder when it gets another
  task.** The turn named the caller's folder, not the one inside it the child
  was started in.

### Added

- **Hooks for a turn that failed and a call that was refused.**
  `harness::hook::on-post-turn-failed` hears of a turn that failed or was
  stopped, with the reason and the failure's code, and
  `harness::hook::on-post-call-refused` of a call that did not run, with who
  refused it. Both only watch.

- **A picture of the MCP App a call brought.** `harness::app::picture
  {session_id, entry_id, dark?, again?}`, internal, for the page that shows the
  call: the app's page is read from the call's own server, told the stored
  input and result, drawn by `browser::render-html` and kept with the session.
  What a hook changed is not handed to the app. An app that loads from outside
  has no picture. Needs a browser worker whose `render-html` takes `app`, and
  an mcp-client that says which server stands behind a name (`mcp.identity`).

- **The session's status says which failure a turn ended on.** The write of
  `error` carries `failure { code, resets_at_ms? }` beside the words, for iii's
  turns and for those another harness reports a code for, so a chat list can
  tell a used-up usage limit
  (`llm.usage_limit`) from any other failure. Needs a session-manager that keeps
  it (`status_failure`); an older one ignores the field.

- **A hook after a conversation moved to another folder.**
  `harness::hook::on-post-folder-change` hears of the folder it left and the
  one it works in now, whether a message named it or a call moved it there.

- **A hook can tell another harness's agent something with a message**
  (`harness::hook::on-pre-prompt`). The harness asks once per turn, before it
  hands the message over. The text goes beside the message, as the turn's
  `note`, and stays in the chat as a notice once the worker says that it goes with
  the message (`note: true` in the turn's answer). It stops nothing: a deny is
  ignored and a hook that fails is skipped. Only for harnesses that declare
  `notes`; `harness::harnesses::list` names `pre_prompt` for them.
- **An `on-pre-call` hook can cover the chats of other harnesses.** Its args
  take `harnesses` (globs; omit for iii's own chats, as before), and the worker
  of a harness asks through `harness::hook::report` (internal) before its agent
  runs a call. A hook can refuse the call there and never approves one; one
  that changes or holds it refuses it.
  `harness::harnesses::list` says under `hooks` what a hook can do in each
  harness; one that says nothing is reached by none. In a hook's input `step`
  and `depth` are optional now: iii's own chats always send them.
- **`harness::hooks::list` says what hooks there are** (internal): every hook
  point with what an observer may answer (`deny`, `hold`, `mutate`), what a
  failing observer means, and the observers active now in the order they run.
  The points are defined in one table; their names, inputs and behaviour stay
  as they were.
- **Skills and MCP servers on or off, per project or in general.** A project and
  the Chat settings take `tools: { skills: { "<name>": true | false }, servers:
  { "<name>": true | false } }`: the project's switch counts first, then the
  general one, else a name is on. `harness::projects::update` and
  `harness::chat-settings::set` change only the names they hold, and `null` takes
  one away; only a person changes the switches, an agent's call with `tools` is
  refused. iii's own agent, its sub-agents and side chats don't get a skill that
  is off in their list, search or profile and can't load it, and every
  `mcp::<server>::*` function of a server that is off is denied and not offered.
  A switch counts from the next turn, which also tells the agent not to follow a
  skill it had loaded. Other harnesses get `tools_off: { skills, servers }` with
  each turn; one that goes by it declares `capabilities.tools_off`, which
  `harness::harnesses::list` passes on. The verbose `harness::status` shows
  `tools_off` with who switched each name. `harness::projects::list` answers
  `tool_switches`: without it the harness is older and drops `tools`. Skill names
  come from `directory::skills::list` (iii-directory's new `name`), else from the
  id's last part.
- **What a person picks for a model, as one list.** `harness::send` takes
  `options.model_options`, `[{ id, value }]` from the model's
  `option_descriptors`: effort, speed, and whatever another harness offers.
  iii's own loop runs them as `thinking_level` and `provider_options`, which
  stay for older clients. `<ns>::harness::turn` gets the list as
  `model_options`, or from a client without it the exact effort as
  `reasoning_effort`, so one `thinking_level` has no word for (`max`) arrives
  too; a worker that does not know the fields ignores them. In a side chat the
  picks must say what its conversation runs at. A chat that moves to another
  harness leaves them behind.
- **An effort the next model does not have.** A chat that moves to another
  model keeps its effort only where that model lists it. Else the turn runs at
  the nearest level below, or at the model's default for a level iii does not
  know, and a notice says so.
- **What a person should know before the first message to a harness.** A
  harness may describe a `notice {text, url?}`, such as whose account pays for
  it, and `full_only: true` when it can't ask before a step and so takes no
  message in a conversation on Manual or Auto. `harness::harnesses::list`
  passes both on; one of an unknown shape is left out.
- **A conversation can ask the person first** (chat-harnesses Part 9).
  `options.functions` takes `ask` and `ask_each`, beside `allow` and `deny`: a
  call only they reach waits for a permission card in the conversation, which
  any device answers; only that answer runs it (`harness::function::resolve` does
  not). A card of `ask` offers "Always allow this here", for that function in that
  conversation. A policy that asks stays with its conversation
  whatever policy a later client sends, and its sub-agents are held to it; `rev`
  numbers a client's editions of it, so that a message sent under an older one does
  not bring that back. After the `pre_call` hooks, which are told of it
  (`limited: true`), so a yes given on approval-gate's card is enough. A pipe, a
  batch, a schedule, a queued message, a bridge or a command of iii's shell is judged
  as the strictest of the calls it names. An observer that stays is not told of what
  such a conversation did itself, so that it can't notify itself in a loop. An older
  harness refuses what only the new lists reach. No agent calls or observes
  `approval::*`, in any conversation.
- **Another harness's conversation can be told what it is for, and held to such a
  policy.** `capabilities.instructions`: the turn carries the send's
  `options.system_prompt` as `instructions`. `capabilities.limits`: the turn
  carries `limited: true`, with `person: true` when a person wrote its message, and
  the worker asks `harness::limits::check` about each shell command, which reads an
  `iii call` as the function it names, and leaves alone what a commit message, a
  search or a note says of iii. A worker that takes no turn may say why
  (`{ accepted: false, reason }`), and the person reads it. New,
  internal: `harness::limits::check`, `::always`, `::get`, `::forget`. Such a
  conversation doesn't switch harness. One that doesn't declare `limits` gets no
  message under such a policy (`limits_not_held`), unless the policy says that the
  person knows: `unheld: true`, which its turns carry too. A worker may say why it
  holds nobody to one now (`limits_detail` of its description, in
  `harness::harnesses::list` and in the refusal).
- **A voice call in any conversation, not only in a side chat** (home-views H60–H64).
  `options.voice.returnable` gives words said aloud back in every conversation when
  something waits for a tap. `harness::side-chat::said` takes `own: true`: what a call
  heard and said is written there, and an agent that keeps a conversation of its own
  gets it once, beside its next message (`said` of a turn and of a steer, for a harness
  with `capabilities.said`; at the head of the message for any other).
  `harness::on-turn-started` carries `entry_id` on another harness's turn. In a
  conversation with limits iii is told that a card, not words, takes the yes. No agent
  calls `voice::talk::*`.
- **An agent may stop its own chat's servers.** `shell::servers::stop-own` hears
  from the call's metadata (`__harness_own_turn`) which chat's own turn calls it.
  Only the turn loop sets that, also for a call the person released.
  `shell::servers::stop`, the person's, is refused to agents, as a call, a
  binding's target and an observed function.
- **An agent's `shell::exec` names its session**, as its `shell::exec_bg` does:
  the harness puts the calling session on it, over one the model wrote, so a
  server the command leaves running can be shown with its chat.
- **Side chats of a Claude Code conversation** (chat-harnesses H34–H40). A
  harness that describes `side_chats` has them: iii sessions that consult the
  conversation, on a model of their own, and may do what it may do at that
  moment. New, internal: `harness::side-chat::consult`, `::digest`, `::said`,
  `::settle`, `::take-back`, and the tools `harness::side-chat::source::search`
  and `::read`. `harness::send` takes `options.consult.agreed` and
  `options.voice.settles`. A call is judged by the very words it runs with, once
  more when its card is allowed, and what is not wholly understood is a card.
  Secrets of a known shape are masked on the way to a model. Needs a
  provider-claude-code with `claude-code::permissions::check`; an older one
  answers `side_chat_unsupported`, as before.
- **A message can be for now or not at all.** With `options.drop_if_refused:
  true` on `harness::send`, a turn in another harness that is refused before its
  agent got the message (its account could not be read, say) holds no later
  message back, and neither a later send nor `harness::retry` hands that message
  over again. Without it nothing changes.
- **A send that is queued answers `entry_id`**, in iii's own loop and in another
  harness: what `harness::unqueue` takes the message back by.
- **A held message is a card** (held-messages §1). `harness::ask::open` takes
  a fourth object, `held_message`: a message another session sent that an
  agent holds until the person delivers or declines it. The Needs-you index
  lists it as kind `message` (`Message from ‹name›`), always high risk and
  with no quick answer. `harness::ask::withdraw` takes the reason `expired`,
  for an agent whose own deadline ran out; an earlier harness keeps it as
  `other`.
- **Codex conversations run on their account** (harness-hub W8). A harness
  that describes `account_family` of a family another worker holds (`codex`,
  acp-client's built-in Codex) gets an account at each turn, resolved as
  Claude Code's is: the conversation's `accounts.codex`, its project's pin,
  else the default account its owner lists. `<namespace>::harness::turn`
  gets `account {id, source, family, name}`; the turn record, the verbose
  `harness::status` and `harness::on-turn-started` carry `family` and `name`
  (absent for Claude Code's, as before). A pin with no owner to place it, or
  to an account the owner no longer lists, fails the turn
  (`harness.accounts_unavailable`, `harness.unknown_account`) in the
  family's words; no pin and no owner runs as before, on the agent's own
  sign-in, and says so when the default the owner listed last was another
  account (`source: "fallback"`, `why`). An owner that answers it can't
  read its accounts fails the turn as retryable
  (`harness.accounts_unavailable`). `harness::report` takes `account {id,
  why}`: the account a worker ran the turn on instead, which the record
  then names. A multi-account family's `used_by.conversations` counts each
  account's conversations; a single-account family's counts those its
  turns named too.
- **An agent can say that its own conversation is done**: `harness::settle`, with a
  session-manager that has `session::settle`, also as the target of an observer
  ("once these pull requests are merged"). It reaches no other conversation.
  While something in a settled conversation waits for the person, it is open.
  A pinned conversation, and one in which a message the person wrote still waits,
  is settled by nobody but them.
- **A snoozed conversation is back when it needs the person**, with a
  session-manager that has `session::snooze`. A question, an approval or
  anything else in the Needs-you index ends the snooze of its main conversation,
  a sub-agent's and a side chat's too, and so do a turn that failed and a message
  the person sends. A question that was open when they put it to sleep does not.
  `harness::needs-you::list` answers `wakes_snoozed: true`: a client offers snooze
  only when it is there.

### Fixed

- **A message is not both taken back and run.** In another harness,
  `harness::unqueue` could answer `removed: true` for a message the end of the
  turn before was just starting. The end of a turn now claims the message it
  starts, as iii's own loop does, and one that is claimed is not taken back.
- **A compaction keeps the last question when the harness wrote after it.** A notice to
  the model (the session context changed, a skills update, what a hook adds, a rejected
  result, a reply that was cut) is a user message, so a compaction took the newest one for
  the start of the last exchange, and a forced `/compact` summarised the question it came
  after. The harness now tells context-manager which messages nobody sent
  (`options.notice_indices`), in a compaction of any kind. A message of the person's, a
  steer, another agent's message, a sub-agent's report and an observer's notification still
  begin an exchange. A last exchange too large to keep whole is cut as before. A forced
  `/compact` of a conversation with one exchange answers that there is nothing to compact,
  notices or not. An older context-manager ignores the list and cuts as before.
- **What you asked for last goes along when a chat moves to another agent.** A long chat is
  shortened for the new agent, to your first message and the newest items. Several long
  results after your last message pushed that message out. It is kept now, before what is newest.
- **`compose::validate` no longer answers about another file than the one
  named.** Every `compose::*` call of a turn is pinned to the project's compose
  file, so a `compose::validate` that named a file the agent had written got the
  project's file checked and a clean answer, and the agent delivered a file that
  starts nothing. A call that names another file is refused
  (`compose_validate_file_not_read`) and says the file was not read.
- **A read that fails while the harness starts no longer costs a session its
  observers.** The startup sweep gave up on it, and nothing observed those
  bindings again: a parent then heard of its sub-agent's end only at the
  report's deadline, six hours later. The sweep now runs again, and a list of
  bindings it cannot read never makes it wait for a worker to connect. A start
  that finds an observer's id still held reads the binding again before it takes
  the id over, and leaves alone an observer that a spawn put there meanwhile.

- **A state change missed while the harness was away is delivered after a failed
  read too.** A one-shot observer of a state key reads that key once it observes
  again. When that read failed, or the store did, or the session's own harness
  had not connected yet, the session heard nothing before the observer's
  deadline. The harness now tries again until then.
- **What a summary costs is counted.** `harness::metrics::usage` left out the calls
  that write a compaction's summary, often a conversation's largest. They now add to
  the conversation's row of the day like an answer does, for `/compact`, an automatic
  compaction and one made during a turn, also when it failed or was stopped. Needs
  context-manager's `calls`; with an older one a summary counts as one call whose cost
  is not reported, so the window is not `complete`.
- **A worker's card opens while another of its cards waits.** `harness::ask::open`
  took only the session's running turn, and a card ends the turn it opens in, so
  an agent whose sub-agents asked for two permissions at once had the second one
  refused with `stale_turn`: the person saw it only in the agent's terminal. While
  a card of the same worker waits in the session, its last turn takes the next one.
- **Stop reaches a sub-agent that is just starting.** A stop lists the chat's sub-agents once, so
  one whose session was made a moment later ran on after its chat had stopped, until a second
  stop. A `harness::spawn` whose turn is being stopped now gives the sub-agent no turn and answers
  `parent_stopping`, as one into another harness already did, and the stop lists the sub-agents
  again at its end and stops what the turns it ended had started meanwhile.

### Changed

- **The model reads a file's name where the message mentions it.** A user message's
  `@attachment(id="a_…")` tokens reach the model as the names of their files (`compare
  report.pdf with login.png`), with the id beside a name that two files share, and with the
  token kept beside the name of an earlier message's file. In a message that names a file it
  carries, the `<attachment>` note of each picture stands right before the picture and tells
  which of the message's pictures it is. A compaction record keeps the names of the files
  before the tail it leaves (`file_names`, up to 16 KiB, the oldest forgotten first), so that
  the kept messages are sent as they were. Titles, previews, side chats, memory queries and the
  context given to another harness's agent get the names as well. The transcript keeps the
  tokens, and a message without them is sent byte for byte as before. A conversation that
  already has such messages is read anew once, on its first turn after the update: its cached
  prefix changes, and a model whose reasoning is bound to that prefix loses the earlier
  reasoning.
- **Why an answer failed stays out of the next request.** An answer cut off halfway is
  resumed without the provider's error in the message, and the text a new agent gets of an earlier
  conversation (`harness::handoff::render`) leaves out the `error` entries and what an ACP agent says
  it failed on, and marks the answers that are only half there. The person sees the errors as before.

- **The question card is a record where the composer takes the answer.** A console that answers
  questions in its composer says so (`host.chat.answersQuestions`); the card then shows what is
  asked, and with the answer the options and what was chosen. Permission requests and every other card still
  take the answer themselves, as they all do on an older console and in a read-only transcript.
- Observer terminology: "wake" / "arm" is now observe / observer / observing / notify in every
  model-facing text, notice, error and doc. `harness::status` answers `observing` (was
  `expects_wake`) and, verbose, `observers` (was `armed_wakes`); both old keys still go out with
  the same values as deprecated mirrors for workers built before the rename. The turn record
  writes `fired_observers` and still reads `took_wakes` from records stored before. A
  `harness::switch` refused by a live observer says `reason: "observing"` (was `armed_wake`).
  The notices read `[notification] observer expired without firing: …` and
  `[notification] observer removed: …` (were `wake expired unfired:` / `wake removed:`);
  transcripts already stored keep the old prefixes. Integration scenario ids and the e2e
  scenario `timer_wake` take observer names (e.g. `timer-observer`, `timer_observer`), and the
  integration runner's `arm` phase is now `observe`. The observer notices and refusals say
  observe where they said watch (an observer with no known source reads `an unknown function`),
  and the docs call iii function calls function calls; the usage-report keys keep their names
  (`tool_calls_total`, `tool_call_errors_total`).

- Claude Code's accounts, with a tmux that knows these fields: a sign-in's code goes to
  `tmux::accounts::login_code` as `secret_code`, masked in iii's traces, unless tmux's schema
  says it takes only `code` (read once until tmux's functions change); with no schema to read,
  `code` goes only after tmux turned `secret_code` down for its shape. A sign-in is told on the account tmux says it landed on
  (`landed_on`) before what the switches since tell, and one tmux signed in but can't place
  (`failed` with `unreadable`) is `done` with no `result` and the problem `unreadable`: never
  failed, its account never removed, also when a cancel finds it so. While tmux's list can't
  be read after a `failed` code, it stays `checking`. Without tmux's account to read after a
  sign-in, `result.default` is whether the account it landed on was the default.
- An account made for a sign-in is removed with `only_if_signed_out`: one tmux says is signed in
  stays, the person's; one it can't tell yet (`signing_in`, `unreadable`) is tried again later.
  A tmux whose schema doesn't take it has none removed: the account stays, signed out.
- `pin` of a window to `null` sends `over_project: false`: the window goes back to its folder's
  project's account (to an older tmux, which would move it to the default one, it answers
  `not_supported` and changes nothing), and the answer says
  `source: "project"` with `project_id` when its project pins it. `pins` leaves out the windows
  only their project pins.
- A send may hold its session to its folder with `metadata.fs_scope.boundary: "workspace"`,
  whatever `filesystem_boundary` is and with or without approval-gate. Its scoped calls
  (`coder::*`, `shell::fs::*`, an exec's `cwd`) then stay in the folder; a command that an
  allowed `shell::exec` runs is not a scoped call. The session, its later turns, its sub-agents
  and its side chats keep the folder and the functions they were opened with: a later
  message may narrow them, never widen them, and a sub-agent in another harness is refused
  (`session_held`). A message that names a folder outside it is refused, and so is one that asks
  for the hold while a turn without it runs. `harness::filesystem::info` answers
  `session_boundary: true`.
- A copy of a held session (`session::fork`) is held as well: its first
  turn keeps the folder and the functions of the conversation it was copied from.

### Added

- **Spoken side chats**: `harness::send` takes `options.voice: { heard?, returnable? }`, a message
  said aloud whose reply is read aloud. In a side chat a notice asks for a short reply that names file and
  line, once while it stays in the window, and another says how far a cut reply was heard. Such a
  message never answers a question card and is never a command, and the agent is told that a
  microphone may hear somebody else.
  With `returnable: true` the message goes no further than what waits for the person's tap: it is
  refused (`waits_for_person`), or leaves the queue unread (`harness::on-message-returned`).
  `harness::side-chat::summarize` takes `items: true`: it
  waits for the reply, up to a minute, and returns each conclusion with the message it was said in
  (`{ turn_id?, entry_id?, summary?, items? }`), kept in the side chat's
  `side_chat_summary_items`. A side chat in which the person sent nothing answers
  `{ items: [] }` and asks no model. Without them both answer as before.
- **What a person picks for a model, as one list.** `harness::send` takes
  `options.model_options`, `[{ id, value }]` from the model's
  `option_descriptors`: effort, speed, and whatever another harness offers.
  iii's own loop runs them as `thinking_level` and `provider_options`, which
  stay for older clients. `<ns>::harness::turn` gets the list as
  `model_options`, or from a client without it the exact effort as
  `reasoning_effort`, so one `thinking_level` has no word for (`max`) arrives
  too; a worker that does not know the fields ignores them. In a side chat the
  picks must say what its conversation runs at. A chat that moves to another
  harness leaves them behind.
- **A project can have an icon of its own:** an emoji, a symbol or one or two
  letters in the project's colour, a picture (PNG, JPEG or WebP, up to 48 KB),
  or only the coloured folder, set with `harness::projects::update { icon }`;
  `{ kind: "none" }` leaves it to the client again. `harness::projects::list`
  answers it, a picture by its `version` only, and `icon_kinds`; the new,
  internal `harness::projects::icon` answers the picture.
- **The worker of another harness learns with every message whether a person
  wrote it.** `<ns>::harness::turn` and `<ns>::harness::steer` always get
  `person`, `true` or `false`; before, only `true`, and only in a conversation
  with limits.
- **A worker's question card takes a free-text question, a longer list and a choice with no
  free text.** In the `request` of `harness::ask::open`, a question with no `options` is one
  the person types the answer to, a question may have up to 12 options (it was 4), and
  `free_text: false` on a question makes it take only its options: the card shows no
  "Something else" row, and an answer with `other` text for it is refused. A model's
  `harness::ask` keeps its 2 to 4 options and its free-text row, and is refused when it sends
  `free_text`. The Chat's question card shows each of the three.

- **"Switch now"** (harness-hub D393–D395): `harness::accounts::switch_now { harness,
  conversation }` (internal; the person approves) has the Chat harness that runs a conversation
  on Claude Code's accounts stop what holds its move (its answer, its sub-agents, then its agent
  with its background commands) and start it again, idle, on its account:
  `{ state: moved | unchanged, account?, stopped: { answer, sub_agents, commands } }`.
  `set_default` takes `now: true`: once tmux answers `waiting` for the Chat's conversations alone,
  the Chat harness that runs each stops what holds the switch in them
  (`<namespace>::accounts::stop-holders { account, conversations }`), and tmux's list is read
  again until the switch goes through (never a new switch: a newer choice of the default made
  meanwhile ends it, `replaced`, and nothing more stops).
  While anything else holds it (a terminal, a window, a conversation that went to work after the
  stop), nothing stops, and the answer is `waiting` with it. Each of the Chat's conversations among
  `waiting_for_sessions` (the answer, and `switch.pending` in `list`, asked only while a switch is
  pending and for 1.5 s at most) has `conversation`, `answering`, `sub_agents` and `commands`.
  Older Chat harnesses and clients go on as before.
- **Whose apps show is the person's choice.** `harness::app::servers` and
  `harness::app::choose {server?, namespace?, choice, identity?}`, internal:
  `show` or `dont_show` for one server, or for all that have no choice of their
  own. When another server stands behind a known name, none of its apps shows
  until the person has said yes to exactly that one (`identity`). Agents can call nothing under
  `harness::app::`.
- A side chat's fork and a conversation moved to another harness (`harness::switch`) drop
  `metadata.account_in_use` (P156): neither runs on the account it names.

- One contract for the accounts of every harness, `harness::accounts::*` (harness-hub W1):
  `list`, `usage::read` and `pins` (public; agents may read them), `sign_in::start`, `status`,
  `input` and `cancel`, `set_default`, `pin`, `update`, `remove`, `rules`, `dismiss` and
  `resolve` (internal), and the private event `harness::accounts::on-changed`. Accounts come by
  family: `claude-code`, still held by the tmux worker, whose `tmux::accounts::*` stay as they
  are, and `codex` (its usage) where tmux reads it. `start` without an account makes one and
  signs it in; it goes away again when the sign-in ends without `done`, unless it holds a sign-in
  all the same. `input` takes the code as `secret_value`, which iii's traces mask. `cancel` answers
  `checking` while Claude Code may still save the sign-in. `remove` with `delete_files` is refused
  (`in_use`) while a Chat turn runs on the account, and a turn that starts there meanwhile doesn't
  run on it. Errors are one JSON object with a `code`. The event is a hint to read again, carries no link or code, and has the
  harness observe `tmux::on-changed` only while something observes it. A row of
  `harness::harnesses::list` names its family in `account_family`.
- **A private card for a secret.** The card of `harness::ask::secret` shows who
  asks and in what words, the one command the value is for, its folder and the
  variable each value goes into. The page gives what is typed straight to the
  `secrets` worker and tells the harness only that it is saved. The value is for
  one use, within an hour. The agent isn't shown it. But it can change what the
  command runs, and the command, or another one the agent runs meanwhile, can
  show it the value; the card says so. A key of several lines keeps its line
  breaks, and a known kind of key pasted into the message while the card is open
  goes into the card. A key the person kept out of the message is filled in by
  itself when a hidden field has its name, and the card says so. The card is T3
  Code's; its notice is in `NOTICE`.
- `harness::accounts::*` serves every family a worker holds (harness-hub F3, F4): a worker with
  `<prefix>::accounts::describe` is found by it, and its families are listed, signed in, changed
  and removed through its own functions. Today those are `codex` (provider-openai-codex) and
  `antigravity` (provider-antigravity); a later one needs no change here. This is the version that
  provider-antigravity's notes call the harness's next one: with it, clients reach agy's account.
  Families are read at the same time, and one whose worker fails stays, `unavailable`, with its
  error. `codex` shows tmux's reading only while no worker holds it. `claude-code`, `codex` and
  `antigravity` are their own workers', whoever else claims them; another family that two workers
  claim as well is neither's. A worker of another contract keeps its families listed,
  `unavailable`. A request about an account or a sign-in goes to no other worker than the one they
  came from. `on-changed` tells their changes, and that a family came or went.
  Conversations and projects are pinned to accounts of these families in their `accounts`, by
  family id; `harness::projects::update` takes `accounts` for it.
- A `client_ref` answers its sign-in while `sign_in::status` does, also one that ended; with
  another account or shape it is `invalid_input`.
- **An option of a question can carry a preview.** `harness::ask` and
  `harness::ask::open` take `preview` on an option: markdown of up to 4,000
  characters that a client may show under it. The entry carries it while the
  question is open, the result details for good.
  Before going back to an earlier harness, answer or dismiss every open question
  with a preview: that harness can't close its card, and deleting the chat there
  doesn't finish. Starting this version again puts it right.
- **The Auto-compact size reaches Claude Code conversations.** A `claude-code` turn
  carries `auto_compact`: the size of the conversation, its project or the global
  setting, as iii's own conversations follow it. Where none applies,
  `claude_code.auto_compact` of the Chat settings decides: `"default"`, Claude Code's
  own 400,000 tokens on models with a 1M window, or `"model_limit"`.
- A sign-in with `make_default` whose account didn't become the default ends `done` with the
  problem `default_unchanged` and why; `result.default` is what tmux says, or said last.
- `harness::accounts::resolve` answers the default account for a pin whose account is gone.
- A turn on an account whose removal tmux never answered says that tmux isn't answering.
- **A parent hears of a sub-agent that was stopped.** When a person or another
  chat stops a child alone, its parent gets one report, in iii and for a child
  in another harness: `[notification] child ended: … status=cancelled`, which
  chat stopped it when that is known, what it had written so far, and not to
  start the task again unasked. Then the parent goes on; before, it ended as cancelled without a
  word. The notification's `child_report.status` is `stopped`. A child stopped
  with its parent or by it, and a deleted one, stay silent.
- **The pre-call hook says which chat started this one.** Every
  `harness::hook::on-pre-call` input carries `started_in { origin, chain,
  worker?, chain_cut?, name_only? }`: `origin` is `person`, `chat`, `worker`,
  `unknown` or `unrecorded`, and `chain` the sessions above, the nearest first.
  `name_only` says that a start in this line was by a client only its own name
  speaks for. Whoever decides on a call needs to know which chat started this
  one; an observer that does not know the field ignores it. The harness records
  it in its private state before the first turn, from what the engine says of the
  call that starts it, and never changes it. A turn whose start it cannot record
  is refused; one in a session whose store gives no creation time runs, and reads
  `unknown`.
  A chat from before the harness kept this is `unrecorded`.
- **How long a sub-agent's last turn took.** `harness::context-items` lists `subagent_turns`: when
  the last turn of each sub-agent started and ended, at any depth and in any harness. `started_at_ms`
  and `ended_at_ms` of `subagents` stay the times of the session, which a rename moves.
- **An answer can carry files.** A row of `harness::ask::answer`'s `answers`
  takes `attachments`, the `image` and `file` blocks of a user message; they
  arrive as blocks of the message the answer becomes. A harness worker says
  `takes_files: true` in `harness::ask::open` when its agent gets them; without
  it an answer with files is refused and the card stays open.
  Before going back to an earlier harness, answer or dismiss every open question
  of another harness's agent that takes files (`takes_files` on its entry): that
  harness can't close a card with a field it doesn't know. A question answered
  with files is missing from its lists, and its entry stays when the chat is
  deleted there. Starting this version again puts both right.
- **Agents link the chats they name.** The default prompt says to write
  `@session(id="…")` for a chat, never a bare id, also without the `judge`
  worker, whose `<mention_providers>` block was the only thing that named it.
- Permissions: agents may call those three reads; sign-ins, `set_default`, pins, edits, removals
  and rules need the person's approval, as `tmux::accounts::*` do; `resolve` is denied.
- **Compact before a message** (`harness::send` `options.compact_first`). The
  turn's first step compacts the conversation, then runs the message; another
  harness that takes `/compact` gets it first, with the message queued behind
  it. The context snapshot says until when the provider has the conversation
  cached (`cache_expires_at_ms`), so a client can offer this to a person who
  returns to a long one. `compaction.idle` in the Chat settings turns the offer
  off (`never`). The harness looks once more before it compacts: a client that was
  behind doesn't cost a conversation its history that another device went on with or
  compacted meanwhile.
- **A question can leave the agent working.** `harness::ask` takes
  `keep_working: true`: the turn goes on, and the answer joins it or starts a
  new one. The entry and the result details carry it. A chat message with a line
  for each question of such a card closes only the open card it fits best; when
  two fit alike, all stay open. A turn that finishes with a question still open
  now reads `awaiting answer`, and withdrawing the last open question clears
  that. What the model reads about an ask now says, for each mode, whether its
  turn ends. The entry keeps when its answer was given
  (`answered_at`), so a Stop pressed after it still holds when the delivery is
  late, for an hour and until the harness restarts.
  Before going back to an earlier harness, answer or dismiss every open question
  with `keep_working`, and let a given answer arrive: that harness can't close
  such a card, deleting the chat there doesn't finish, and neither does its start
  while an answer is under way. Starting this version again puts it right.
- Skipping Claude Code's permission prompts (claude-code-skip-permissions §1-§3). The Chat
  settings gain `claude_code: { skip_permissions }` (`false` by default, always in
  `harness::chat-settings::get` and `on-changed`; `set` takes `true`, `false` or `null`, refuses
  anything else with `bad_setting` and a `field`), stored in the `harness-chat` entry and left out
  while off, so a rollback still boots. A project gains `skip_permissions: { mode: "inherit" |
  "on" | "off" }` (`inherit` by default, also for projects stored before it), taken by
  `harness::projects::create` and `update` (an update without it, or with `null`, keeps it;
  another value is `bad_setting` with `field: "skip_permissions"`) and listed on every project
  (a stored mode this harness cannot read is kept as written but lists, and counts, as `off`).
  Each turn of the `claude-code` harness that reaches its worker resolves it when it starts (the
  conversation's project when it says `on` or `off`, a sub-agent's or a side chat's being its
  root conversation's, walking up the parents; else the global setting) and passes
  `skip_permissions: { on, source: "project" | "global" | "unresolved" }` to
  `claude-code::harness::turn`, always, `on: false` included; projects or metadata that cannot be
  read make the turn ask (`on: false`, `unresolved`, a warning logged) and never fail it. The
  turn record keeps it and the verbose `harness::status` shows it next to `account`. No other
  harness gets it.
- **What a merge starts with, for all projects and for one.** The Chat setting
  `repositories {remove_agent_credits: true | false, merge_method: "merge" |
  "squash" | "rebase" | null}`
  (`harness::chat-settings::get|set`) and the same object on a project
  (`harness::projects::create|update`), where a field that is missing follows
  the Chat setting. The harness only keeps them: the console merges.
- An agent's sub-agent in another harness (tech-specs/2026-12-chat-harnesses H32).
  `harness::spawn` takes `harness`, an id of `harness::harnesses::list`: from an agent's turn,
  `"harness": "claude-code"` starts the child as a Claude Code conversation, with an iii child's
  linkage (taken from the turn, never from the arguments), depth and fan-out guards, answer and
  report: its end notifies the parent with `[notification] child <name> finished: …` and the last
  reply its agent wrote (`failures` mode and a silent cancel as for iii children). Its turns go
  through `<ns>::harness::turn` with `parent_session_id` (kept on the turn record), the named
  `model`/`provider` (checked against `harness::harnesses::models`), `thinking_level` only for a
  harness that declares `effort`, and the caller's folder as `cwd` (or `options.filesystem_root`
  inside it). Only a harness that declares both `permissions` and the new catalogue capability
  `delegation` (its worker clamps a sub-agent's permissions; iii declares `false`) runs one, so an
  older worker is never handed one whatever the deploy order; options that configure an iii
  agent are refused by name, and a direct `harness::spawn` call that names `harness` is refused.
  The agent re-tasks only its own sub-agent (a spawn with its `session_id`, queued behind a
  running turn, never steered), and never while a card waits on the person. New
  `harness/rejected` codes: `iii_only_options`, `outside_caller_root`, `unknown_model`,
  `not_a_delegated_child`, `child_waits_on_person`, `delegation_outside_turn`,
  `delegation_needs_approval`, `parent_stopping`, `invalid_session_id`, `task_command_prefix`,
  `task_control_character`, and `unsupported_by_harness` with `what` `delegation` or
  `thinking_level`. The parent's Stop and a
  session-tree delete cancel a foreign child's turn. H18 stands: an agent's `harness::send` to a
  foreign session is still `agent_send_unsupported`, and its message now points at
  `harness::spawn` with `harness`. The default prompt says how to hand a task to Claude Code.
  The child's agent runs with the person's own permissions there. With approval-gate, each
  delegation needs the person's approval: one starts only on the release of the gate's hold
  (which holds every spawn into another harness, whatever the policy;
  `delegation_needs_approval` otherwise). Without approval-gate, delegation follows the engine's
  trust like every other agent call. An agent can no longer call `harness::function::resolve`. Before anything is read for it: a
  stopping parent starts none (`parent_stopping`), a named `session_id` is letters, digits, `_`
  and `-` (`invalid_session_id`), and the task cannot start with `!`, `/`, `&` or `#`
  (`task_command_prefix`: Claude Code's terminal reads them as commands, `!` running a shell
  command unasked) nor hold a control character (`task_control_character`). The child's folder
  is passed with its links resolved, and a re-task cannot name another one. The child's reply
  reaches the parent quoted between `<sub_agent_reply>` lines, framed as the sub-agent's output;
  a failure held for the person's retry is no ending (`terminal: false`), so the parent is notified
  once, when the retry ends.
- Permission cards v2, relay states and the Needs-you index (tech-specs/2026-12-chat-harnesses
  H27–H30; the ide project permission-requests). `harness::ask::open`'s request may carry one
  `permission`, `trust` or `terminal` object (at most 16 KiB as JSON), kept as given in the
  entry, `harness::ask::list` and the ask events; a model's `harness::ask` has no such fields.
  `<ns>::harness::answer` also gets `by` (`by.user`, the answering device), and `by.channel` takes
  `notification` for an answer from a notification's action.
  `harness::harnesses::list` passes on `capabilities.permissions` from a harness's
  `<namespace>::harness::describe` (`false` when absent; iii declares `false`): the apps show the
  Permission rules screen (`<id>::permissions::list|remove`, `retry-relay`) for a row that has it. The new internal
  `harness::ask::relay` lets the worker an answer went to say how it reached its agent
  (`applying`, `applied`, `failed` with `attach`, one line of at most 512 bytes): the entry
  keeps `relay` and `harness::on-ask-relay` fires, never a second settle. Its caller must be the
  connection that registered `<deliver_to>::harness::answer` (the engine-stamped
  `caller.worker_id`, checked with `engine::workers::info`), in a call of its own; anything else
  is `ask.relay_not_owner`. A relay left `applying` for 120 s becomes `failed` ("no update from
  the provider"). `harness::ask::withdraw` takes `reason` (`answered_in_terminal`,
  `turn_stopped`, `hook_gone`; an unknown one is kept as `other`) and `detail`, kept as
  `withdraw`; a turn the harness ends withdraws that turn's cards with `hook_gone` when its
  worker is gone, else `turn_stopped`. The internal `harness::needs-you::list` and the private,
  closed `harness::on-needs-you {item_id, root_session_id, op, revision}` give what waits on a
  person: open cards (`permission`, `question`, `trust`, `terminal`), failed relays
  (`relay_failed`) and approval-gate's held calls (`approval`), rebuilt at start and reconciled
  with `approval::list-pending` on every engine worker change and every minute (a gate that is
  gone holds nothing). A permission item is high risk when its provider says so or a D19 high
  mark is present; `quick` answers only a normal-risk card with one question (two
  `harness::ask::answer` call templates: the client adds `by`). Item ids are
  `ny_q_<n>_<session>.<question>` and `ny_a_<n>_<session>.<call>`; the revision's high-water
  mark is kept in state (`harness_needs_you`), so a restart counts on past it. Agents can call
  none of the new functions.
- `harness::on-ask`, `harness::on-ask-settled` and `harness::on-ask-relay` carry
  `root_session_id`, the root of the asking session's tree, so an app can observe one
  conversation with `input.root_session_id $eq …`; it is left out when the tree does not
  resolve.
- Agents cannot call or observe another harness's agent options:
  `<ns>::harness::options::get|set|reset|on-changed` are the person's, from the composer.

### Fixed
- **An agent is told that another chat wrote to it, not the user.** A message
  with a `sender` opens with one line in the model's request that says so and
  names the chat. The transcript and pre-generate hooks do not get it. Other
  harnesses' workers get it in the message they are handed, except before a
  command or skill.
- **A conversation says who started it, when no person did.** A worker that
  sends `session.metadata.started_by: { name?, id? }` with the `harness::send`
  that creates a session, in any harness, is recorded as
  `metadata.started_by { kind, worker, name?, id? }`: `kind` is `schedule`,
  `workflow` or `worker`, `worker` the engine's name for the caller, `name` and
  `id` its own words for what started it. An observer's send, or an
  agent's the harness cannot place, leaves none, and one such a request carries is
  dropped. A `started_by` that is neither an object nor `null` is refused.
- **What you might write next.** `harness::next-prompt {session_id}`, internal,
  predicts the person's next message in an open chat with the small writing
  model, once per reply. On by default; `next_prompt: { enabled }` in the Chat
  settings turns it off. Needs the `writing` worker.

- **The end of a turn in another harness is announced when its queue cannot be read.** The end
  reads the session's queued messages after the turn is written as ended, and a read that failed
  there returned its error: no `harness::on-turn-completed` went out, a parent agent was not told
  that its sub-agent ended, and the worker's resend was answered as stale, so nothing announced
  it later. The end now goes out as `terminal: true`, and the queued messages, which could not be
  read, start when the session's next turn ends.
- **Messages and chats name who is behind them alike.** A `harness::send` with
  `session.metadata.started_by` also marks its message with `sender { kind,
  worker, name?, id? }` (`worker`, `schedule` or `workflow`), in a chat that is
  there too. A chat an agent starts from its turn records `metadata.started_by {
  kind: "session", session_id, name? }`, with the title it had. Both come from the
  call.
- **The summary of a quiet chat, written before its cache ends**
  (`compaction.idle: "before_cache_expires"`). Two minutes before the provider's
  cache ends the summary is written from it, and the conversation stays whole:
  who returns later compacts with it at once, or keeps everything.
- **A turn in another harness that ended on a question is not announced with none open.** The end
  of such a turn counts the session's open questions for `harness::on-turn-completed`, and a count
  that could not be read went out as `open_asks: 0`: the board moved the card on while its agent
  waited on the person. It now goes out as `1`, so a reader of the event holds and reads
  `harness::status`, which has the count or says that it cannot be read.
- **`harness::metrics` reports a session another harness runs as complete once its turn ended.** It
  read only iii's own turn record, so `complete` stayed `false` for ever for a Codex or Claude Code
  conversation, and for every tree with one: a caller waiting for it never went on, and the card
  always said "partial". It now reads that harness's turn record, and for a sub-agent the other
  agent started itself, the status its worker wrote. As in an iii session, a turn that ended on a
  question is complete, and `open_asks` tells of the question. A refused turn held for a retry stays
  incomplete until it is retried, and so does a session with a message still queued. A turn that
  starts while the transcript is read makes that answer incomplete.
- **A default model for new chats, for the engine and for a project.** The Chat
  setting `new_chats: { default }` and a project's `new_chats`
  (`inherit`, or `set` with its `default`) hold a harness, a model and its
  options. `harness::send` that starts a chat and names no model runs on the
  project's default, else the global one, where it failed before; a profile's
  model and one the send names win. A person's message or a schedule can start
  another harness this way, any other send only `iii`.
  `harness::new-chat-model` answers the same rule with the defaults it passed
  over and why.
- **`@model` and `@project` in a chat.** The harness offers its projects and the
  router's models to the `@` menu (`harness::mention::model::*` and
  `harness::mention::project::*`, internal). Naming one tells iii's own agent
  what is meant and changes nothing: the chat keeps its model, and a project's folders
  get no more readable.
- **A message sent right after a Stop is answered.** While the stopped turn still ended, the
  message joined its queue and the turn's end dropped it: the person saw it in the chat with
  nothing after it. A person's message that comes after `harness::stop` now gets the next turn; so
  does one that joins a stopped turn while a function of another worker runs. As before, what
  already waited in the queue is dropped with the turn (the ADE takes it back to the composer
  first), an agent's or an observer's message starts nothing, and a second Stop ends the new turn.
  The turn record keeps `stopped_at`, `written_at` and `opened_at`: stamps taken when the stop or
  the message came. They only go up, so their order holds when the system's clock is set back.
- The `origin` of a reply's entries names the folder its step worked in (`root`), so a relative
  path in it still leads to the right file after the conversation moved to another folder.
- **A Stop pressed right after a message stops it.** A send takes a moment to start its turn; a stop
  that came in that moment found nothing to stop, and the reply was written all the same. Now the
  turn starts stopped: the message is in the chat, marked as stopped, and the model is not asked.
  Two stops are not about that message: one that was refused, because the session or its sub-agents
  could not be read, and the one that only ended the compaction at the end of the turn before (a
  second stop is).
- A client that sends a queued message again, because the harness died before it answered the first
  time, gets `deduplicated` and no second answer. The key was noted only when the send returned; now
  it is also noted before the message leaves the queue.
- **The summary written in the background** (`compaction.background` in the
  Chat settings, off by default). When a conversation is nearly full, its
  summary is written beside the turn and swapped in between two steps or
  turns, so the turn no longer waits for "compacting context". An edit, a
  branch switch or another compaction throws it away. Its tokens count toward
  the account's usage whether or not it is used.
- **The agent knows which day it is.** Once a day a conversation is told the date in the person's
  time zone (`options.time_zone` on `harness::send`; UTC without one), as a notice, so the prompt
  cache holds.
- **A message sent again after the harness died is answered once.** The turn started first and the
  send's `idempotency_key` was noted after it, so a harness that died in between answered the retry
  with a second turn. The turn record now keeps the keyed sends it took in (`sends`), written with
  the turn itself, and a retry that finds its key there gets `deduplicated` with the first turn's id.
  The keys are noted as before when a next turn replaces the record. The same goes for a turn that
  another harness runs. A stopped turn that nothing follows gives its keys up: the retry is what
  gets that message an answer.
- **A conversation's title can be written again.** `harness::regenerate-title
  {session_id}`, internal, reads the whole conversation and answers `renamed`,
  `unchanged` or `superseded`. `metadata.title_writing_at_ms` says while a
  title is being written, a first one too, and a rename in between always wins.
- **The usage over a window also by day.** `harness::metrics::usage` with
  `by_day: true` answers `days`: every UTC day of the window since the harness
  counts, with the tokens and the cost of each model, and whether something of
  that day was not reported or not read. Without it the answer is as before.
- **An effort the next model does not have.** A chat that moves to another
  model keeps its effort only where that model lists it. Else the turn runs at
  the nearest level below, or at the model's default for a level iii does not
  know, and a notice says so.
- **`/goal` lets the agent go on until something is reached.** `/goal make the
  tests pass` starts a turn, and after each one a small model
  (`writing::check`) says whether the goal is met. While it is not, the next
  turn starts by itself, for 25 turns at most. The goal pauses, and says why,
  when the agent makes no progress or a turn fails, and waits for you when the
  agent asks something, on a card or in its reply; Stop ends
  it. `/goal` shows it, and `/goal pause`, `resume` and `clear` do what they
  say. Only a person can set or resume one, only in iii's own loop. The
  session metadata key `goal` holds a copy for clients.
- **`harness::ask::list` says when it is incomplete.** `unreadable` counts the
  stored entries this harness could not read. They were left out with a line in
  the log, so a caller could take the list for every open question.
- A whole-stack kill no longer breaks a session for good. The state worker saves the turn
  record on a timer, so a kill could roll it back a step while the transcript kept the step's
  reply and the results of its calls. The redelivered step then generated again over that reply
  and left the results without their call, which the OpenAI Responses backend rejects on every
  later request. Now a step whose reply already has a logged call result replays that reply and
  rebuilds the lost call checkpoints from the transcript, without generating or running anything
  again, at the `max_turns` cap too. A generation whose count the kill lost is counted then, so
  the cap still holds. A call that may have been running at the kill closes as interrupted. A delivery ahead of
  the record runs the record's step at once instead of waiting about two minutes for the orphan
  redrive. A request never carries a function result without an earlier call, so a session
  already broken this way continues.
- **A project says whether its new chats get a git worktree, and holds its
  scripts.** `harness::projects::create|update` take `worktree {mode: "inherit"
  | "on" | "off", base?, from_remote?}` and `scripts` (at most 50 `{id, name,
  command, icon?, on_worktree_create?, wait?, on_done?}`), refused with
  `bad_setting`. Projects that inherit follow `new_chats` of the new Chat
  setting `worktrees {new_chats, from_remote}` (`harness::chat-settings::get|
  set`), off by default. A project without a `from_remote` of its own follows
  that setting's, whatever its mode. The harness only stores them: the console makes the worktree.
- **A conversation in another harness gets the name its agent gives it.**
  `harness::agent-named {session_id, title?}`, internal, for the worker that
  runs the agent: the first title replaces a client's provisional one, never
  one the person typed or the harness wrote, and does not move the
  conversation in the list.
- A message with only a picture or a file no longer breaks the conversation. The clients send
  it with an empty text block, the harness stored that block, and Anthropic refused every
  later turn of the session ("text content blocks must be non-empty"). The harness now drops
  the blank block when it stores the message and when it builds a request, so a conversation
  already broken this way works again with its next message.
- **A fork of a whole chat can keep what its agent knew.** `harness::fork` tells
  the chat's worker the original's last turn (`last_turn_id`) when the copy holds
  all of it, so an agent that can copy its own session does, instead of getting
  the messages as text.
- **A chat can leave an agent whose worker is gone.** `harness::switch` refused
  with `release_failed` and `worker_gone: true` can be repeated with
  `anyway: true`.
- The context meter fills for a conversation another worker runs (an ACP agent, Claude Code).
  The context a harness worker reports was kept on its turn only, while the ADE's meter reads
  the `harness_context` row, so it said "waiting for usage" for good. Its breakdown shows one
  "Used by the agent" row, since such an agent does not say what fills its window.
- **A message sent into another agent's running turn says whether the agent has read it.**
  `harness::status` lists it in `steered[]`: not read yet, read, or never confirmed before the
  turn ended. A worker takes part with `confirms_read: true` in its answer to
  `<namespace>::harness::steer` and `read` in `harness::turn::report`.
  Messages that joined one of iii's own turns are listed as read.
- **What another chat sent is not listed as yours.** Pictures and files of a
  message with a `sender` are `received` in `harness::context-items`, not `sent`.
- `harness::context-items` lists the files an ACP agent read, edited, deleted and moved
  (`agent::read`, `agent::edit`, `agent::delete`, `agent::move`), and the pages it fetched
  (`agent::fetch`) as `fetched` links.
- A restart during delivery no longer loses a queued message. The harness keeps the row until
  the transcript accepts it and retries a failed deletion once. If cleanup still fails or the
  worker stops after appending, the console may show an already delivered row until the next
  drain. The harness refuses edits and withdrawals for that row and reuses its entry id on
  retry so the message appears only once. A message delivered as a turn ends still starts a
  turn if cleanup fails. Repeated failures on that same row cannot keep starting turns.
- **Older models are marked in every harness's list,** so that a picker can fold
  them away: `harness::harnesses::models` answers `legacy: true` for those of
  Claude Code, Codex and other agents too, by llm-router's model file. Needs an llm-router with
  `router::models::older`; with an older one the lists stay as they were.
- **A recording a person attaches reaches the model.** A model that takes audio
  gets the file in every request of the turn its message belongs to, and in no
  later turn. For any other model `voice` writes a WAV down on this machine,
  and the transcript stays in the conversation as quoted material. Everything
  else keeps the note that names the file. A `recording` entry says which it
  was. The SDK copies the payloads into traces unless
  `III_DISABLE_TRACE_PAYLOADS=1` is set.
- `harness::context-items` counts a pull request's checks: `check_counts {total, passed, failed,
  running}` beside the word in `checks`. Skipped and neutral checks are in none of them. An
  earlier run of a check that was cancelled no longer makes `checks` say `failing`.
- **Old worktrees can go by themselves.** The Chat setting `worktrees` takes
  `tidy_after_days` (1 to 365, or `null`, the default: never). Once a day the
  harness has the `ide` worker remove the worktrees it made that nobody used for
  that long and that hold nothing to lose, and never one a chat still works in.
  Only the person's own apps set the number of days (`person_only`). Needs an
  `ide` worker with `shell::worktree::sweep`.
- **A message remembers which chat sent it.** When a chat's agent calls
  `harness::send`, the message carries `sender { kind: "session", session_id,
  title }`: in the transcript entry, on `harness::status` as
  `queued[].sender`, and on a send to the agent's own chat. The harness fills
  it in from the call and drops what the request says; it counts only on a call
  the agent made itself, from the harness's own connection as the engine names
  it, so another client cannot pass for a chat, not through
  `harness::function::call` either. A person who edits a queued message makes it
  theirs. `title` is the title at that moment, for a chat that
  is gone. It is not part of `origin`: memory, search, titles and
  question cards treat the message as before. A message without a `sender` is
  not proof that a person wrote it. Needs a session-manager that keeps the
  field; an older one drops it.
- **A sub-agent can have a git worktree of its own.** `harness::spawn` takes
  `options.isolation: "shared" | "worktree"` (default `shared`), in every
  harness. With `worktree` the child works on a new branch in a new worktree,
  made from the commit its parent has checked out; uncommitted changes stay
  out. The answer (`worktree {branch, folder, note?}`) and the notification of
  the child's end name both. No worktree, no child: the spawn is refused
  (`no_worktree`). Needs an `ide` worker with `shell::worktree::create`.
- **A Stop can leave the queue where it is.** `harness::stop_and_hold
  {session_id, on_their_way?}`, internal, holds those messages the same way and
  then stops the turn. `harness::stop` and a parent's stop of its sub-agent hold
  those messages too, instead of writing them into the chat unanswered. In a chat
  another harness runs, every stop holds all that waits: its end used to start the
  next message, so the agent went on. An agent that somebody stops in its own
  terminal counts when its worker says so (`harness::turn::report` →
  `stopped_by: "person"`); with a worker that does not say it the queue goes on, as
  before. Words said aloud that can be given back (`options.voice.returnable`) are
  (`harness::on-message-returned`), not held. What the other harness's own worker
  queued goes on. An older harness does not know held messages: after going back to
  one it sends them like any other.
  A client without a Resume needs no change if it sends the person's
  messages with an `idempotency_key`: the next one sends what is held. A parent that
  stopped its sub-agent sends a task again that is still wanted; what a caller wants
  to run after a stop, it sends after the stop.
- **Turns of other harnesses are in the usage over a window.**
  `harness::metrics::usage` left out every conversation that runs in another
  harness, and could still answer `complete: true`. A turn there is now added to
  the daily ledger when it ends, with what its worker says it used (`usage` of
  `harness::turn::report`), under `<harness>::<model>`. A turn whose worker names
  no cost or no tokens counts as not reported, so the answer is not `complete`. So
  does a generation in iii whose provider names no input or no output tokens. What
  the harness reports to iii stays the same: the tokens and cost of a session
  another harness runs are left out of it.
- **`/compact` waits its turn.** Sent while the agent works, it takes its place in the
  queue and runs when the turn has ended; what was sent after it is read when the compaction
  is over. `harness::send` answers `queued: true` then, without `compaction`. "Send now"
  runs it at once beside the turn, as every `/compact` did before, and a queued message can
  be edited into one. A Stop ends a `/compact` that runs in a chat without a turn, and holds
  what waits behind it.
- A Claude Code sub-agent's report never carries Claude Code's own sign-in words. Its sign-ins
  are tmux's Claude Code accounts, signed in from the iii app or the ADE, yet an agent read
  "Not logged in · Please run /login" in its child's failure and told the person to run
  `claude` with `CLAUDE_CONFIG_DIR` and `/login`. The parent's `[notification] child ended`
  (and the notification's `child_report`) for a child of the `claude-code` harness now says, in place
  of an error with a line of Claude Code's own sign-in errors, that its sign-in was refused,
  that the accounts are signed in from the apps, not in a Claude Code session, and that a
  `harness::spawn` into the same `session_id` runs it again once that is done. A line is one
  when Claude Code's error opens it, or follows a label that ends in ": ", as Claude Code
  writes it ("Not logged in ·", "Invalid API key ·", "OAuth token revoked ·", "Login
  expired ·", "Please run /login · API Error: 401 …", "Failed to authenticate. API Error:
  401 …", a 401 "API Error" about the sign-in, "Agent terminated early … error type
  authentication_failed"); "Step 2 · Please run /login first" or "gh: not logged in (HTTP
  500)" is not, even in a failed child's error. Only a failed child's error says so: its
  quoted reply, failed or not, is the child's, and keeps every line but those, each left out
  with a line that says so and claims nothing failed; a line that only mentions "/login" or
  `authentication_error` (a page, a handler it wrote about) stays. `harness::status` (so what
  an agent reads after its observer notifies it) hands out a `claude-code` session's
  `result_error` and `stop_reason`, and those of an iii turn on the `claude-code` provider,
  the same way: a failed turn's sign-in error in those words, any other text with only
  Claude Code's own error lines left out. provider-claude-code already words these failures
  so and runs the turn again once by itself; this covers an older worker's records and a
  reply that quotes them. Other harnesses' and providers' words are untouched.
- **A chat can be forked in every harness that can copy one.** `harness::fork`
  copies a chat up to a finished reply into a chat of its own, which goes on
  where the original was: the same instructions, model, effort, project and
  folder. A copy of a sub-agent or a side chat is an ordinary chat; a side chat
  about one decision, or one that consults a conversation in another harness,
  can't be forked. Nothing is sent, and a copy that can't go on is deleted.
  Agents can't call it.
- **What a person should know before the first message to a harness.** A
  harness may describe a `notice {text, url?}`, such as whose account pays for
  it, and `full_only: true` when it can't ask before a step and so takes no
  message in a conversation on Manual or Auto. `harness::harnesses::list`
  passes both on; one of an unknown shape is left out.
- **The person can enter a secret for a command that failed without one.**
  `harness::ask::secret-for {session_id, function_call_id}` opens the private card
  for a `shell::exec` call whose result says which credential it lacked
  (`missing_secrets`, from `ide`), without the agent asking. The harness reads the
  command and the variables from the chat and refuses what doesn't fit. The agent is
  told when the value is saved, and nothing otherwise.
- **An observer can collect.** With `collect: true` on `harness::observe`, and by
  itself with a `rule`, a repeating observer that notifies delivers its first
  event at once and what comes right after it together, `{ collected, events }`;
  past `rule_turns_per_hour` (20) and `rule_turns_per_day` (100) it slows down.
  One that only sets itself off stops: `harness::observers::list` has
  `stopped { at, missed }`, and the transcript says why. Other observers are
  delivered as before.
- **An agent can say what only the person can do.** `harness::waiting::needs-person
  { what, ids? }` marks what its conversation waits for: "Wake the Mac". The conversation
  is then in `harness::needs-you::list` with the new kind `action`, and leaves it by itself
  once the wait is over or the person writes. There is nothing to press or to type into.
- A conversation of an external harness (`claude-code`, an ACP agent) that `harness::send`
  created, or sent to, never joined the project of its working folder: the external path left
  before membership on send, so its project's account pin and `skip_permissions` were ignored
  and the turn followed the global settings. It is now stamped as an iii conversation is
  (only without a `project_id`, `"none"` kept; the default folder only for a conversation the
  send creates), before the turn starts.
- An iii agent's `harness::ask` card stayed `open` (and a `question` item of the Needs-you index
  for every app) after the person answered it the way its tool result says, with their next
  message: the apps send the card's `Header: answer` lines through `harness::send`, and only
  `harness::ask::answer`, dismiss, withdraw, expiry and purge closed the entry. A person's message
  to the session through `harness::send` now settles the session's open cards of the iii model
  asked before it was sent, just after the send has answered (its result and latency never wait
  on the ask store): state `answered`, outcome `answered`, `by: {channel: "message"}` (a new
  channel, set by the harness only: `ask::answer` and `ask::dismiss` refuse it), the message text
  as `answer_text` (at most 4,096 bytes), and `harness::on-ask-settled` and the Needs-you item as
  on every settle. Nothing is delivered or appended: the message is the answer. A send is a
  person's only when it carries an `idempotency_key` (every app, ADE and terminal-client send
  does), has no session stamp, is no observer's activation, and its engine-stamped caller is not
  one of the workers that send on their own (`a2ui`, `acp-client`, `code-runner`, `control-plane`,
  `eval`, `iii-cloud`, `kanban`, `security-scan`, `sentinel`, `workflow`); `/compact`, a message
  without text, a deduplicated retry and the harness's in-process sends (a side chat's summary
  prompt) never are. An unkeyed send (the iii CLI, a script) settles nothing. A worker's card
  (`deliver_to`, or a `permission`, `trust` or `terminal` object) is still answered through
  `harness::ask::answer` only. A settle that fails is tried again (1 s doubling to 60 s, 10 tries
  in all, then left to the boot heal); closing one card gives up after 16 compare-and-set tries
  against writers that keep changing it. A person's send stamps its idempotency record (written
  on the send path already) with `person: true`; the transcript row itself stays origin-less,
  because any origin marks a user row as no person's for memory, session search and handoff. The
  legacy `harness::ask::settle` closes the card's entry too, delivering nothing (`answered` with
  `by.channel` `chat`, or `dismissed`), tried again the same way when that fails. At boot, in the
  background, an open card of the iii model closes when the console's `harness::ask::settle`
  record names it, or when the transcript after the card's result holds a later user message (no
  origin, not a card's delivered answer, sent after the card was asked) that is stamped a person's
  in that session or, sent before this harness began stamping, is the card's own formatted answer:
  one `Header: label` line per question in order, each answer an option label (a multi-select's
  labels in option order, joined with `, `), never an Other text. The first boot records when
  stamping began (`harness_ask` key `/person-stamps-since`, written once). Each session's
  transcript is read once for all its open cards and the first answering message settles a card;
  a session that cannot be read is logged and tried again on its own (up to 10 tries) while the
  others settle. Cards stuck by an earlier harness that the person answered through the card leave
  the Needs-you index without anyone writing again.
- **A pin is the person's.** An agent's call to `session::pin` or
  `session::unpin` is refused.
- A worker's relay state set while its card's answer was in delivery left the card
  `answering`: the close now keeps it.
- The 120 s watch of an `applying` relay could be lost: an older `harness::ask::relay` call
  finishing after a newer one cancelled the newer one's watch, and a watch whose state read
  failed gave up. A card's relay write and its watch now go one at a time (boot recovery reads
  the card again first), and the watch tries again, waiting 1 s doubling to 60 s, until the
  state answers; a newer state still ends it. When boot recovery cannot read such a card, it
  goes on (a saved answer is still delivered) and watches the card again in the background
  (1 s doubling to 60 s), from its state then. A relay of a multi-select answer that names no
  `choice` takes the answer's first pick.
- **`harness::restart::preview { workers, stop? }` says what a restart would interrupt**
  (internal): the chats at work that the workers' stop reaches, each with what happens to
  it (it ends, may end, loses the call it is making, or goes on by itself), and how many
  background commands and terminals end. A harness says with `capabilities.outlives_restart` that its
  running turns go on when its worker restarts. What could not be read is named.
- **A chat at its usage limit looks again as soon as there is room.** When another
  chat on the same model and account gets an answer, the ones that wait for that limit
  try at once instead of at the time the provider named, every 30 minutes at most.
- **A run remembers which chat stopped it.** `stopped_by`, the same shape and
  known in the same way, on `harness::status`, on
  `harness::on-turn-completed` and on every turn of the tree that was stopped
  with it, in iii and in other harnesses. The first stop decides. The
  transcript gets one `turn_stopped` entry (`{ turn_id, stopped_by }`); a
  person's stop writes none.
- `harness::ask::open` for a question id that already had a card answered as if the new card
  were shown while the first one stayed. The same open again answers the stored card while it
  is open; a different one is refused with `ask.question_id_taken`, and one for a card no
  longer open with `ask.question_closed`. A turn the harness ends withdraws all of its open
  cards, however many earlier turns' open cards the session holds (one page of 200 could hide
  them).
- **The report of a sub-agent that takes longer than six hours still comes.**
  When a report's deadline passes, it moves on while the child works, without
  waking the parent, also when it passed while the harness was down. An ending
  that was missed is delivered then. The parent gets `no report arrived in 6 h`
  only when the child is gone or cannot be read.
- **A chat that moves to another agent says how that went.** The
  `harness_switch` entry of `harness::switch` names both agents with their
  model, and the account where there are several. It says "handing over" until
  the new agent has read the earlier messages, then "handed over" with how many
  messages and calls it got and how many were left out, or that it failed, why,
  and who has the chat. It also is a plain sentence, for a client that knows
  nothing of it. A line that could not be written comes with the next message.
  `metadata.earlier_harnesses` lists the agents that had the chat.
  `harness::turn::report` takes `model` and `earlier` for it, and
  `harness::handoff::render` answers `messages` and `calls`.
- A Needs-you permission item offered `quick` answers that could not work: a scalar `choice` on
  a multi-select question (refused by `harness::ask::answer`), and answers while the card's
  answer was already reserved (`answering`). `quick` is now only on an open card whose one
  question is single-select, so a reserved answer sets the item again without it. A reply of
  `approval::list-pending` without a `pending` array no longer clears the approval items
  (`{"pending": []}` still does).
- A Needs-you card could stay under the wrong conversation, or stay after it settled, when a
  session lookup or the note's read of the entry failed and the card got no other write: such
  a note is tried again (2 s doubling to 60 s), reading the entry as it is then, until it
  finishes. A note schedules or cancels that retry under the card's lock, so an older note no
  longer cancels a newer one's. An item that moves to another tree fires
  `harness::on-needs-you` `clear` for the root it left and `set` for its new one, at one
  revision.
- **`harness::accounts::list { session_id }` says which account a chat runs
  on.** `chat: { family, account_id }` is the account a turn that starts now
  would take, by the turn's own resolution, for iii's loop and for every other
  harness; `null` when it runs on none, or that can't be told now. A client no
  longer has to work it out from pins, projects and defaults.
- **A permission card names the sub-agent that asks.** Claude Code asks for its sub-agents in the
  chat that started them. The card now says "Look into the tests asks", and the name opens the
  sub-agent's chat.
- **What a chat waits for, in one list.** `harness::waiting::list { session_id }`,
  internal, names a chat's sub-agents, commands, observers, timers and the cards
  that need a person, and says whether the agent goes on by itself afterwards
  (`waiting`) or the thing only runs along (`running`, a dev server), so that
  every client shows the same. A command goes by the agent's words or its
  program's name, never by its command line.
  `harness::waiting::stop { session_id, id }` ends one of them, and
  `harness::on-waiting-changed` says when to read the list again.
- Needs-you revisions are kept before anyone can see them. The harness restores the
  high-water mark before it registers `harness::needs-you::list`, and does not start when the
  mark cannot be read or the new one written (20 tries, 250 ms apart; a missing mark is a
  first run); likewise it is not ready until the cards are rebuilt from the ask store (a saved
  card that cannot be read fails the try). A mark is never written below the one kept, and a
  reconcile keeps a mark covering its whole batch, counted from where another run's mark moves
  the counter, before applying it; when it cannot, the batch waits for the next round.

- Background shells and monitors of another harness (tech-specs/2026-12-chat-harnesses H26).
  A harness can declare `capabilities.background` in its `<namespace>::harness::describe`
  (`false` when absent; iii declares `false`): its worker keeps each conversation's
  background shells and monitors in `<id>::background::list|read|stop|on-changed`, with
  acp-client's wire. The catalogue keeps the flag and `harness::harnesses::list` passes it
  on, as `steer`; the apps show the Chat's background tray for a row that has it and whose
  four functions are listed. Agents cannot call `*::background::list|read|stop|on-changed`
  (H18's suffix list): they read and stop another agent's processes.
- **An agent knows which device a message was written on.** `harness::send` takes
  `options.from: { device: { name, form }, system, app }`, and "here" in the person's words
  means that device. The model is told in one line when the device changes, in iii and in
  every other harness; it is stored with the message as `from` and is a claim of the client
  that nothing is allowed because of. The Chat setting `tell_device` turns it off for new
  messages from all devices. `harness::edit_queued` takes `from` too.
- Claude Code accounts in another harness (tech-specs/2026-12-chat-harnesses H22, H23).
  A harness can declare `capabilities.accounts` and `capabilities.retry` in its
  `<namespace>::harness::describe` (both `false` when absent; iii declares both).
  - `accounts`: every turn that starts in it (a send, a queued message, a notification, a
    retry) is resolved to a tmux Claude Code account as an iii `claude-code` turn is
    (D139: the conversation's `claude_account`, its project's pin, else the global), and
    `<namespace>::harness::turn` gets `account {id, source}`; no tmux, no `account`. A pin
    to a removed account fails the turn before the worker runs, with the iii loop's error
    notice (`harness.unknown_account`, `details {account}`); accounts that cannot be read
    (asked twice) fail it with `harness.accounts_unavailable`, retryable. The turn record
    keeps the account; `harness::status` shows it (verbose) and
    `harness::on-turn-started` carries it.
  - `retry`: `harness::retry` on the conversation's failed last turn starts a new turn in
    its worker with `retry: true` and no message, on the failed turn's inputs and a newly
    resolved account; nothing is appended. A turn refused before its worker ran (an
    account it could not use, or metadata that could not be read), or one its worker did
    not take, or that its worker reports `undelivered`, is retried with the message it never
    handed over instead; after such a refusal, or a worker's `undelivered` end with a
    `failure`, the later queued messages stay queued until that retry's turn ends, and a
    send or notification that arrives meanwhile is queued behind it while the harness starts
    that retry itself (once per new message; refused again, the new message stays queued).
    A send from the harness's own worker (work its agent already runs) starts at once.
    `busy` while a turn runs, `nothing_to_retry`
    when the last turn did not fail; a harness without `retry` still answers
    `unsupported_by_harness`.
  - `harness::turn::report` takes `failure {code, retryable, details?}` for a failed end
    (a Claude Code usage limit is `llm.usage_limit` with its window, reset and account),
    which `harness::status` answers as the turn's `failure`, and `undelivered: true` when
    the worker failed before it handed the message to its agent (the retry hands it over).
- **A standing rule keeps the user's own words.** `harness::observe` takes
  `rule: { text }`, the sentence the user asked for ("every time the build
  fails, look why"). Each notification of that observer ends with it, so a session still
  knows what to do after a compaction, and `harness::observers::list` and the
  `observer_fired` records show it. The prompt and the function's description
  say how "every time" is set up: `once: false`, the rule and an end. An
  observer without a `rule` works and reads as before.
- A message sent while another harness works goes into its running turn
  (tech-specs/2026-12-chat-harnesses H24). A harness can declare `capabilities.steer`
  (iii declares it); the turn record keeps it from the turn's start. A `harness::send` for
  a running turn of such a harness that is not being stopped, with nothing queued before
  it and not sent by the harness's own worker, is offered to
  `<namespace>::harness::steer { session_id, turn_id, harness, message, user_entry_id }`
  (3 s) before it would be queued; when the worker takes it, the message is appended then
  and the send answers `merged: true` with the running `turn_id`, as iii's steering does.
  A refusal, an error or a timeout queues it as before; notifications still wait for the
  turn. Agents cannot call `*::harness::steer` (the H18 guard, here and in code-runner).
- **A schedule compacts a long conversation that went cold.** When it sends to one
  over 200,000 tokens an hour or more after its last request, and the provider
  no longer has it cached, the turn compacts first. A saved schedule says so with
  the new `options.unattended` of `harness::send`, which any scheduler can set, so
  it needs this cron worker too. `compaction.idle: "never"` turns it off.
- Agents cannot call `claude-code::*` (provider-claude-code's Chat harness: the observer
  that ends a conversation's background session, the list of its terminals), whatever a
  policy says, as for `acp-client::*`; fp and code-runner refuse them too.
- **A fork can be merged back into the chat it came from.** `harness::merge-fork
  { session_id }`, internal and denied to agents, appends what the fork added
  since it was forked, or since it was last merged, to the source as one
  `model_notice` of kind `fork-merged`: at most 32,000 bytes of text, marked as
  another conversation's words, which the source's next turn reads. No turn
  starts, and the entry is no message, so memory, search and titles leave it
  out. Refused as `merge_refused` with a `reason` while either chat works, when
  the source is deleted, archived, read-only or runs in another harness, when
  the fork is from before session-manager kept where it begins, and when there
  is nothing new. `harness::handoff::render` keeps such an entry.
- **An agent can ask for a secret that one command needs.**
  `harness::ask::secret {label, reason, command, fields, url?, timeout_min?,
  keep_working?}` opens a card; what the user types goes to the `secrets` worker
  and the agent gets a `secret://` reference for that exact `shell::exec` call.
  The agent isn't given the value; the command can still show it.
  `harness::ask::answer` takes `secret: {saved: true}`, which the harness checks
  with the `secrets` worker, and refuses any other answer to such a card.
  The entry carries the card as `secret`, without its command and
  the id to save under: the console asks for those with
  `harness::ask::secret-card {session_id, question_id}` while the card is open.
  The card closes when its chat is stopped, archived or deleted, or after
  `timeout_min`. Needs a `secrets` worker with `secrets::once::*` and a
  `shell::exec` with `secret_env`.
  Before going back to an earlier harness, save or decline every open card for a
  secret: that harness can't close a card with a field it doesn't know, and
  deleting the chat there doesn't finish. Starting this version again puts it
  right.
- A harness names its icon in `<namespace>::harness::describe`: `mark`, the id of a
  provider mark the apps carry (`claude-code`), and `icon_svg`, its own monochrome `<svg>`
  (at most 32 KiB, llm-router's rule for a provider's). `harness::harnesses::list` passes
  both on, so a new harness shows its icon without an app release. A malformed one is
  dropped and logged; the harness stays listed.

### Changed

- A turn's step reads the chat from its latest `compaction` record (or from the kept tail it
  names, when that starts before it) with `session::messages { start_at }`, instead of every
  page of the active path: on a 2,000-entry compacted chat, 33 entries instead of 2,022. The
  step still sees what it did: the first `runtime_context` entry is fetched on its own, and it
  reads the whole path when a record has no summary or a missing, non-string or off-path
  boundary, when a `message_order` crosses the cut, when the previous step's watermark (or,
  without one, a reply or notice this step wrote) lies before it, when Memory's pre_generate
  hook is bound, and with a session-manager that predates `start_at`. A compacted window
  without the todo call checks the log for a `harness::todo` result only when an open list
  would be told back. That lookup and the `runtime_context` one read the branch the step read,
  and a branch switch between the read's pages, a failed `runtime_context` lookup or one a
  session-manager answered without `start_offset` reads the path whole. A `message_order` moves
  only messages logged before it, so one before the cut never reaches into it. A chat never
  compacted takes one call per page, as before. Compaction, titles, hand-off and the other
  readers still read the whole path.
- **A step that asks Memory reads a compacted chat from its last summary too.** It
  read the whole chat each time, every tool output included. Memory looks only at
  the messages that were sent, of any age, so the step reads those besides.
- **A small model names every conversation, once.** The title comes from the
  person's first message, through the new worker `writing`
  (`writing::title`), as soon as the message is sent; the conversation's own,
  often expensive, model is no longer asked. This now covers conversations in
  Claude Code, Codex and other agents: their agent's later names no longer
  replace the title. Without the `writing` worker a conversation keeps its
  opening words, and the harness tries again at the next message. A
  conversation from before that has a real title keeps it, also where an older
  client left its provisional mark on it.

- `/compact` sent to a foreign harness whose capabilities name `compact` goes to its worker
  as the turn's message, and its agent compacts its own conversation. A harness that does
  not name it still refuses it with `unsupported_by_harness`.
- `harness::link-card` with another ticket on a root session that already links one
  replaces the link instead of refusing (`already links ticket`), so a later goal's run
  shows its own card in the Runs view. The same ticket again still writes nothing, and the
  root's other metadata is kept. Questions accepted earlier keep the card they took.

### Removed

- **Agents no longer write a conversation's one-line description.** The tool
  `harness::set-description` is gone, and a call to it gets the ordinary answer
  for an unknown function. The harness still names a new conversation, but writes
  no description with the title and refreshes none later.
  A sub-agent keeps the name its caller gave it. The setting
  `descriptions.agent_writes` is gone too: a stored one is ignored,
  `harness::chat-settings::get` always answers `false`, and `set` accepts it
  and changes nothing. Descriptions already written stay in their conversations.

### Fixed

- A Claude Code sub-agent no longer shows as failed while it runs. provider-claude-code
  0.4.0 stores each sub-agent's child conversation with `harness: "claude-code"` and
  `metadata.agent`, and no foreign turn record of its own; the status repair (any read of
  a `working` session: `harness::status`, Stop, the boot sweep, the foreign-turn liveness
  pass) took it for a foreign conversation whose turn was lost and wrote `error` ("This
  conversation's turn was lost: the harness has no record of it.") over every live
  sub-agent. A session whose status another agent worker owns (`metadata.agent`) is now
  left alone whatever harness it names; a conversation the apps start in another harness
  (no `metadata.agent`) still ends as lost, and an iii session still goes back to `idle`.
  A sub-agent already left in `error` stays so until it finishes (`done`), unless the
  provider-claude-code with the matching fix writes `working` back on its next transcript
  line.
- **Taking a message out of the queue rings `harness::on-message-queued`**, as editing
  or moving one does, so that every view of a chat stops showing it.
- A sub-agent spawned with no `display.name` and no profile is named by the start of its task,
  in place of a session id. One a person renamed goes by its title among the files of
  `harness::context-items`.
- **A full conversation in another agent goes on by itself.** When a turn fails with
  `llm.context_overflow`, the agent refuses every later message too, also a schedule's
  or another conversation's, until somebody types `/compact`. The harness now sends it
  before the next message, which waits behind it. The refused one is not sent again.
- **Stop answers at once, also while the turn prepares.** Before the model is
  asked, a turn runs its hooks and reads the function list, and holds the
  session's lock all that time. `harness::stop` waited for the lock, and the turn
  noticed the stop only when everything had answered. Now a stop does not wait
  for a lock that is taken: it is written down when the lock is free, and a turn
  that prepares stops waiting for its hooks. Sessions without a running turn are
  still dealt with before the answer, a stop that is answered early outlives a
  restart, and deleting a session still waits for the confirmation.
- **A local model's path no longer goes into the anonymous usage reports.** A
  model named by a path or a model file is reported as `local`. A relative folder
  with no file ending looks like any other model id and stays.
- **A finished answer is kept while the session store is away.** The last write of
  an answer was tried once. When `session-manager` was restarting or slow at that
  moment, the step ran again: the model answered a second time, billed again, and
  the first answer was overwritten. When its storage failed, the turn ended as
  failed. The write is tried again for about a minute now. It and the write of a
  function's result are also tried again when the store went away during the call.
- **Notices** of what needs the person and of how a turn ended, decided once
  for all their devices. `harness::notices::present`, `shown` and `list`
  (internal, closed to agents) are for the consoles, and the private event
  `harness::notices::on-changed {op, notice, ring?, show_on?}` says what to show,
  what to take back, and which one device makes the sound. A notice holds ids and
  a kind (`needs-you`, `done`, `failed`, `limit`), and in `asks` whether an
  approval, input or something only the person can do is waited for, never a title or a word of the conversation.
  Its `news` is the revision that last brought something new.
  What only the person can do makes one sound while it waits, whatever words the agent finds for it, and
  the next in that conversation comes an hour later at the earliest, or when the turn ends.
  Turns that are done together are one notice, a quiet run of a schedule makes
  none, and a restart neither rings again nor forgets.
- **A schedule's message survives a provider that is away.** With `options.carry_on` on
  `harness::send`, a turn that fails at a usage limit, because the provider gives no
  answer or because it wants a new sign-in runs again by itself, with no second message:
  after 2, 5, 15 and 30 minutes, then every hour for a day. `harness::status` and
  `harness::on-turn-completed` say so (`waiting_for_provider`), so do
  `harness::usage-limits::list` (`provider_waits`) and `::on-changed` (`provider_wait`),
  and `harness::usage-limits::dont-wait` takes `by`. A turn that wrote something and then lost
  its provider is not run again, nor one whose failure names no reason. An agent that wants a sign-in now gives its turn the failure
  code `llm.auth_expired`; where the provider or the agent has a code of its own for
  that, the failure's `details` say `signed_out`.
- **After 60 sub-agents in a day, the person is asked.** The new setting
  `max_children_per_day` (default 60, 0 = never ask) counts the new sub-agent
  chats a chat and everything below it started in the last 24 hours. At the
  limit `harness::spawn` waits, in every permission mode, for a card in the
  chat: start up to 60 more, only this one, or don't start it. Other spawns of
  the tree wait behind that card and follow its answer. `max_depth` and
  `max_children` stay as they are. A setting other than the default keeps an
  older harness from booting on the `harness` entry: set it back before a
  rollback, and answer the open cards, which an older harness cannot finish.
- **A chat at its usage limit carries on by itself.** With the new Chat setting
  `limits.carry_on` (`harness::chat-settings`, off by default), a chat whose
  answer hit its provider's usage limit waits until the limit is back and then
  runs the failed answer again, once, as `harness::retry` does, in iii's loop
  and in every harness that declares `retry`. Without a time from the provider
  it tries after 2, 5 and 15 minutes and then gives up. It survives a restart,
  does not start more than 24 hours late, nor while the chat is archived or a
  card is open, and `harness::stop` ends the wait. `harness::usage-limits::list`,
  `::carry-on` and `::dont-wait` (internal) read and change it per chat, and
  `harness::usage-limits::on-changed` says every change. `harness::status` carries
  `waiting_for_limit` while the failed turn is not the end. A sub-agent's parent
  hears of the failure only when the sub-agent no longer waits. A side chat that
  consults another harness's conversation only says when the limit is back. The
  queue waits along, with what observers and other agents send meanwhile, and
  goes on after the answer; it stays held when the wait ends without one.
- **A send no longer asks the engine for its function list.** Every send looked
  there for the directory worker, to find a stored default prompt, and waited for
  the answer: a second on a busy engine. The harness's own copy of the registry
  is enough now when it lists the worker.
- **One queued message can be sent at once.** `harness::send_queued { session_id,
  entry_id }`, internal, puts it into the running turn or starts one with it, and
  leaves the rest of the queue as it is. When the agent doesn't confirm that it took
  the message, it is held (`held_for: "unconfirmed"`) instead of being sent twice.
- **What a person queued doesn't start by itself after a worker's restart.** When
  the worker of another harness restarts or stays away in the middle of a turn,
  messages sent with `options.hold_on_restart` are held, as when the harness
  itself starts again, and go out with Resume or the person's next message.
  Before, the next one started at once, or was written into the chat as failed
  while the worker was away. Other queued messages still do.
- **A way to a phone** for them: `notices.phone_function` in the harness chat
  entry names the function, unset by default. `harness::chat-settings::get` /
  `set` carry `notices {phone, quiet_hours}` and `get` says `phone_available`.
- **Whoever starts chats by the clock can ask first.** `harness::usage-limits::check`
  (internal) says whether a chat, or a new one with a given model, would run into a
  usage limit the harness knows of, and when to ask again.
- **The next agent gets the chat as the person sees it.** The harness's own notes
  to its model went along as the person's words. They stay behind now, and so
  does any kind of entry the renderer does not know. A message another chat sent
  is marked as that chat's. Pictures, the agents' own too, go by name; a message
  with only a picture arrived empty. A reply whose worker stopped halfway goes
  along, marked as cut off.
- **A stopped or failed chat can go on, in every harness.** `harness::resume
  { session_id, turn_id? }`, internal, starts a turn that goes on where the last
  one stopped, after a Stop, any error or the step limit, and then releases the
  held messages. The person's last message is handed over again only when the
  agent never got it. `harness::resume::get` says beforehand whether it can and
  how. `harness::retry` stays, for a failed turn only.
- A turn that names only a model (`claude-code/…`, `codex/…`, a bare id the router
  resolves) no longer stores its replies with an empty `provider`. The final write records
  the provider that served the reply, so `harness::metrics` `by_model` and the
  `harness_model_calls` usage telemetry name it instead of `""`. Needs session-manager's
  `session::update-message` `provider` field; an older session-manager ignores it and the
  provider stays empty as before.
- **`/clear` starts a fresh session in the same chat.** The history stays on
  screen, and the agent starts with nothing from before. It works from every
  client, in iii's own loop and in the harnesses that declare `clear`. Before,
  the model got the word as a sentence, and Claude Code started a session the
  chat didn't follow. Only a person's own message clears a chat.
- **An old message closes only the card that must have sent it.** A question from
  before entries were kept can be answered by a message that names no card. Where
  another card could have sent it as well, the question stays open now, instead
  of its answer being refused and lost. `harness::ask::settle` refuses to record a
  dismissal once the question's answer is given or on its way (`already answered
  by …`).
- **A chat without a project gets a folder of its own.** The first message of a
  new chat under "No project" makes
  `scratch/<date>-<first words>-<id>` in `default_filesystem_root`, where that is
  set and in no Git repository. Before, all of these chats shared the default
  folder. Existing chats, and chats that say nothing of a project, stay where
  they are. `scratch_folders: false` in `harness-chat` turns it off.
  The session's and each iii turn's `fs_scope` say so: `own: true`, and
  `shared_root`, the default folder these chats have in common. A folder the
  person picks meanwhile wins, which takes a `session-manager` with `set_new`.
  **Update `memory` with the harness**: it keeps one bank for all of these
  chats by `shared_root`, and until it is updated each of them gets a bank of
  its own. Nothing is lost: what such a chat learned stays in that bank.
- **A permission card shows what it asks about whole.** A long command was put
  behind "Show more", or split into a list, so Allow could be pressed without
  its end on the screen.
- **A question card without a stored entry is answered once.** Its answer went
  through the chat's composer. While the chat could not send, the card opened
  again after three seconds and a second click queued a second answer; both
  went out later. `harness::ask::answer` now takes such a question too: with
  the new, optional `turn_id` it finds the question in the conversation, and
  the first answer wins, in every tab.
- **The harness says when another harness came or went.**
  `harness::harnesses::on-changed { connected }` follows once the harness itself
  has the change, so nobody has to ask it again on a timer.
- **`/clear` waits its turn.** While the chat works or messages wait, it takes its
  place in the queue (`harness::status` → `queued[].alone`): what stands before
  it runs in the old session, what stands behind it in the new one. It can be
  moved, edited and removed, and an edit to `/clear` makes a queued message the
  command. A Stop holds it with all behind it, and so does a refusal, which the
  chat explains. Before, `/clear` was refused then.
- **Deleting a chat ends the commands its agent left running.** A server or a build
  started with `shell::exec_bg` ran on after its chat was gone, and nothing led to
  it any more; only Stop ended them. `harness::delete-session-tree` now ends those of
  every session it deletes, sub-agents and side chats included, once their calls have
  ended. `keep_jobs: true` in its request leaves them running.
- **A chat's metadata is no longer written back whole.** A send that stored the
  folder, model or language, a worktree the session moved to and a re-tasked
  sub-agent each wrote back what they had read, and so undid what somebody else
  had changed meanwhile, such as a link. They write only their own keys now.
- **A queued message can stay in the queue while it is edited.** `harness::hold_queued
  { session_id, entry_id, held }`, internal, holds it at its place (`held_for: "edit"`)
  until the person is done, so nothing reads it half-written and a client that goes away
  doesn't lose it.
- **A long address on a question card wraps.** The line that says why the agent
  asks shows all of it, on a narrow window too.
- **A message can wait for the running turn to end.** `harness::send` with
  `options.after_turn` keeps a person's message out of the turn that runs: it gets
  one of its own afterwards, on the model it was sent with. Without the option a
  message joins the running turn, as before.
- **Only your own message picks another folder for a chat in Claude Code, Codex or
  another agent.** A message an agent, an observer or a program sends into a chat that
  is there runs in the folder the chat has, whatever folder it names. A chat that
  never stored one stays in the folder of its last turn.
  The turn says that the folder is the chat's own (`follow_folder`), so that its
  agent can go on there.
- **One damaged picture no longer breaks a chat.** When a provider refuses a request
  over a picture, the step goes out again without it, with a marker for the model in
  its place, and a notice in the chat says so. Later messages to that model leave it
  out from the start; another model gets it, and so does this one when you send it
  again. A provider seldom says which picture it means, so the others sent with it
  are left out too. Before, the turn failed, and so did
  every later one, because the picture went out with each of them.
- **A timer keeps its time over a sleep of the computer.** `harness::on-timer`, an observer's
  deadline and a question's were late by as long as a laptop had slept since they were set. They
  look at the wall clock every half minute now.
- **`harness::status` says when an ended turn of another harness is not the
  outcome.** `observing` was always `false` there. It is `true` while a queued
  message starts next, and while a sub-agent Claude Code started itself works
  (until it wrote nothing for 10 minutes) or ended after the turn, less than a
  minute ago: Claude Code then goes on in a turn of its own. Its background
  commands do not count.
- **A question card of a later harness can be closed.** After going back to an earlier
  harness, a card with a field that one doesn't know stayed open whatever the person
  chose, and deleting its chat never finished. The harness now compares what it can
  read of the card. Fields it doesn't know are lost with the next change to the card.
- **A chat can go back to before one of your messages.** `harness::go-back`,
  internal, takes a chat on from before a message of the person. What came after
  stays and can be brought back, and so can the new way. The agent forgets what
  was left, in iii's own loop and in the harnesses that declare `go_back`; queued
  messages are held, and files stay as they are.
- **A message the agent may already have isn't sent twice.** When another agent's worker
  doesn't confirm a message sent into its turn, or the chat can't write it down, the message
  is held as `unconfirmed`. Before, it went out again after the turn, or came back to the
  person as not sent.
- A reply cut at the model's output limit before it made a call or wrote any text (only
  reasoning, or nothing) no longer ends the turn with the task undone: the turn goes on
  with an `output-limit` `model_notice` that asks the model to continue with less
  deliberation, at most 2 times in a row (`length_cuts` on the turn record); the third
  such reply ends the turn as before. A provider error retried between them does not
  reset the count; any other reply does. The cut reply stays in the transcript but is not
  sent to the model again. Under a JSON output contract it keeps its validation retry. A
  reply cut after it wrote text still ends the turn on that text. After a reply kept beside
  an open `harness::todo` list, a next step cut this way also goes on instead of ending on
  the kept reply, which is still the result if the turn then ends with no text.
- **A conversation in Codex or another ACP agent has side chats.**
  `harness::side-chat::open` refused them there. A harness that declares the
  new `capabilities.fork`, and not `side_chats`, runs side chats of its
  conversations itself, in a copy: its worker answers
  `<namespace>::harness::fork {session_id, from_session_id}` before the side
  chat's first turn, and the lock holds the model, effort, folder and account
  of the conversation's last turn. A harness that declares neither still
  answers `side_chat_unsupported`. Agents can't call
  `<namespace>::harness::fork`.
- **`harness::status` answers `result` for a turn another harness ran.** With
  `verbose: true`, once the turn completed, it is the last reply its agent
  wrote, as a sub-agent's report carries it, without Claude Code's own sign-in
  words. An agent gets it only of a sub-agent it started. `reply_unread: true`
  says that the transcript could not be read; the rest of the report stands.
- **What a person queued no longer sends itself after a restart.** A message
  sent with `options.hold_on_restart` that still waits in the queue when the
  harness starts again is held (`harness::status` → `queued[].held`): no turn
  reads it until `harness::resume_queued { session_id }`, new and internal, or
  the person's next message (one that only answers an open card does not).
  Without the option nothing changes.
- **Pull requests, issues and tickets are linked to a chat.** `harness::link`,
  `harness::unlink` and `harness::links` for one chat, `harness::linked-chats`
  for one item. An address of GitHub, GitLab, Bitbucket, Forgejo, Gitea, Jira or
  Linear is enough; any worker links an item of its own by `kind`, `provider`
  and `key`. The links are the root session's metadata (`linked_items`), so
  `session::list` carries them. What was unlinked is not linked again by itself.
- **`harness::status { answer: true }` says what a turn answered**, for every
  harness: `answer { asked, text }`, its one reply to the one message it took
  in. It is left out when anything else joined the turn, or when the reply was
  cut at the output limit or by a content filter, so a worker does not act on half
  a reply. Nothing is read from the session without the flag.
- **A new worker's functions are there at once.** The harness reads the engine's
  functions again when a worker announces itself, with every schema, and when
  functions change. When the first was slow and ended last, it put the older
  list back: a harness or function that had just come was missing for every chat
  until the next change. The reads take turns now, the harness's first one too,
  and one that the engine doesn't answer keeps the list there is. At its start
  the harness listens for changes before it reads, for functions and skills.
- **A refused switch says what really holds the chat.** A sub-agent that has not
  reported back was called an observer to remove, and removing it lost its
  result. An open card is named as a question or a permission, also while its
  turn runs. An archived chat is refused.
- A call an `agent_call` model made under its target's own name (`coder::read-file` with
  `{description, payload}`, which provider-claude-code models send now and then) ran as the
  wrapper would, but stayed in the transcript as the model wrote it: the Chat cards named the
  function and showed `{description, payload}` under ARGUMENTS, and the model saw its own
  direct calls in its history. The harness now records such a call as the `agent_call` it ran
  as, `{function, description?, payload}` under the same call id, in the reply's final write,
  before any hook or dispatch reads it and before the reply is ever sent back to the model.
  Streamed revisions keep the call as the model emitted it (whether a call may be recorded
  depends on what follows it), so its card turns into the wrapper's when the reply ends. A
  stringified payload is recorded as the object that ran; a call with no `payload` records the
  arguments its target got. Readers that unwrap the wrapper (the cards, the reconciliation
  intent, the description `pre_call` hooks such as approval-gate get, the chat files,
  `session::messages-tail` labels, eval) read it like any wrapper call. Left as written: native
  exposure, the harness's own tools, `submit_result`, real wrappers, arguments the turn loop
  refuses (`_partial`, `_raw`, `_invalid`, a payload that is not an object: the refusal quotes
  that text), and a call with a thinking block after it in the same message, whose signature
  covers the call. Stored transcripts are not rewritten.

## 1.15.0

### Added

- Context snapshots report `categories.summary`, the compaction summary, outside
  `system_prompt` (context-manager 1.4.0's `summary_tokens`; an older context-manager
  reports 0).
- `harness::compact {force}` and `harness::send` `options.force` compact a conversation
  even when it still fits, keeping only the last exchange verbatim. `force` is ignored on
  a send that is not a `/compact` message.
- A side chat starts with its conversation's context snapshot, marked `inherited
  {tokens, session_id, entry_id}`, and its own cost at 0. Each next snapshot of the side
  chat keeps `inherited` until a compaction replaces the copied history.
- Chat settings hold `default_model {model, thinking_level}`, the model new conversations
  start with on this engine, for every device. `harness::chat-settings::get` and
  `on-changed` always carry the key (`null` when unset); `set` replaces it whole, `null`
  clears it, and a `model` that is not `"<provider>::<id>"` (up to 200 characters) or an
  empty or over-32-character `thinking_level` is refused with `bad_setting`.
- A configuration entry of its own, `harness-chat` (`default-harness-chat`), holds
  `default_model` and `folder_preload`, so rolling back to an older harness keeps
  booting: the `harness` entry of 1.14 and earlier refuses unknown keys. At boot the
  harness moves either key a pre-release build left in the `harness` entry there.
- `harness::metrics::usage {from_ms, to_ms}` answers tokens and cost per provider and
  model, per conversation (subagents included), for side chats, and per project. It reads
  a daily ledger the harness keeps from this version on, in the state scope
  `harness_usage_daily` (`<yyyy-mm-dd>/<root session id>`); a window that starts before
  its first day is not `complete`. A window over 366 days is refused
  (`invalid_request`); rows older than 400 days are dropped; a row lists at most 50
  sub-agent sessions and counts the rest; titles come from one `session::list` page
  (null for the others).
- `harness::context-items` lists `files`: what the conversation and its subagents read,
  created, edited, deleted or moved, with line counts when known. Rows carry `path`,
  `rel_path`, `actions`, `by`, `own`, `entry_id`, `last_at_ms`, `read_at_ms`, `count`,
  `added`, `removed`, `from`, `stale` and `changed_by`; 200 at most, and
  `truncated.files` counts the rest. The model's file paths are normalized (`.`, `..`,
  double slashes) before they are keyed; a path outside the folder has no `rel_path`.
- The harness notices when a file the agent read changed since: a `file-changed` notice
  in the conversation, a line for the model, and `files[].stale`. It keeps a read ledger
  per session, in a state scope of its own (`harness_read_ledger.<session_id>`, key
  `ledger`: a session's 200 most recently read paths, deleted with the session; the 500
  sessions that read most recently keep theirs), and the last writer of each path
  (`harness_file_writers`, its 5,000 newest entries), and checks at each turn's first
  step and before a `coder::update-file` to a file it read. Ledgers a pre-release build
  kept in one scope (`harness_read_ledger`) move to their own at the start.
- `harness::context-items` keeps its work per call to what changed: an unchanged
  session's index is shared, not copied, and each session's files are summarized once
  per change; the in-memory indexes are bounded by their size as well as their number
  (256 sessions). Line counts are read only for the rows it sends, and a row with a
  change the ide no longer has asks for no more. The subagent tree is listed a level at
  a time, 8 lists at once. The shell's turn log and the read ledger a call read serve
  the next calls until the conversation or a subagent changes, once they had all been
  idle for 10 s (else for 3 s).
- `harness::context-items` links include the pages the agent fetched
  (`source: "fetched"`, `title`, `session_id`).
- A conversation in a folder starts with the coder, shell and web::fetch contracts
  preloaded (`folder_preload`), as many as fit in 10 % of its model's input window,
  counted at three characters a token (the list's last ones are left out first); none
  for a model with an input window under 32,000 tokens or one the router does not
  list. An id several providers serve is sized by the smallest of their windows.
- After a conversation's first turn the harness writes its title once
  (`title_by: "harness"`), unless the person or the agent named it; a client's
  provisional title (`title_by: "client"`) may be replaced. Chat settings say
  `titles: "harness"`. An answer without a title is asked once more, and logged with
  its stop reason and length only, never its text. A title call counts in the daily
  usage only when it reports usage, and a failed one counts as failed. Conversations
  with an `external_source` (imported, or from a channel) and automation sessions are
  not titled.
- Once, when a later turn of a root conversation ends with every sub-agent finished, the
  harness writes the description it wrote after the first turn again, from the first
  message and that turn's reply, unless the person or the agent changed it since
  (`harness_description_at_ms` marks the harness's own).
- An explicit request for sub-agents is treated as an instruction; `harness::send`
  `options.parallel` asks the agent to split the request into sub-agents.
- Retrying a sub-agent's failed turn wakes its parent again when it ends
  (`harness::retry` `report_to_parent`, default true).
- A child report's wake carries `origin.child_report`: `child_session_id`, `name`,
  `status` (`done` or `failed`), `duration_ms`, and `error`, `reply_first_line` and
  `stop_reason` when known.

### Changed

- `/compact` keeps the person's command as a `command` entry (with the time it was
  sent), written only when a compaction starts; the start notice has its own id. One sent while another compaction
  runs answers `busy` under the command's id, and a retry whose row is already there is
  answered as a duplicate. Compaction notices carry `context_before` (and
  `context_after`), and the start notice the `instructions`. A `/compact` that worked
  reads "Compacted · 33k → 15k tokens".
- `harness::metrics` no longer counts the history a side chat copied: a forked session
  reports it apart as `forked`. The anonymous usage report stops taking that history as a
  fork's baseline; a row an older version wrote drops it once.
- `harness::harnesses::models` passes llm-router 1.7.0's pricing `tiers` through.
- The default prompt asks for folder-relative `path:line` file references.
- `harness::set-description` may replace a client's provisional title
  (`title_by: "client"`).
- A seeded `<preloaded_functions>` block (the folder preload, a child's contracts) is a
  prompt-cache section of its own between the stable prefix and the session context, so
  later conversations on the same profile and policy read it from the cache. Sessions
  that started with the block in their session context keep it there.

### Fixed

- Per-session lock entries are dropped once unused, so they no longer pile up for the
  life of the process.

## 1.14.0

### Added

- **Harnesses** (tech-specs/2026-12-chat-harnesses). `harness::harnesses::list {}`
  (internal) answers the harnesses a Chat conversation can run in, `{ default: "iii",
  harnesses: [{ id, name, description, worker, state, detail?, capabilities }] }`: `iii`,
  this worker's own loop, first, then every harness an agent worker describes with
  `<namespace>::harness::describe` (3 s each; a malformed, reserved or repeated
  description is left out). `state` is `ready`, `sign_in`, `install` or `soon`;
  `capabilities` are the composer controls (`model`, `effort`, `profiles`,
  `attachments`, `compact`, `stop`, each a boolean).
- `harness::harnesses::models { harness? }` (internal) answers the models a conversation
  in a harness can pick, `{ harness, providers, models }` in the shape of llm-router's
  catalogue: for `iii`, `router::provider::list` and `router::models::list` passed
  through; for another harness, its `<namespace>::harness::models`. The Chat's model
  picker reads it instead of the router. `harness::harnesses::on-models-changed
  { harness, provider? }` announces a change (for `iii`, llm-router's model and
  provider change events, which the harness now observes).
- `harness::send` takes `harness`. Only `iii` runs here: another id is refused with
  `unsupported_harness`, and `iii` for a session another harness runs with
  `harness_mismatch` (both `harness/rejected`). Without it, a send runs as before.
- Every session this worker creates (sends, sub-agents, side chats) records
  `harness: "iii"` through `session::create` / `session::ensure` (session-manager 1.4.0;
  an older one ignores it).

### Fixed

- A session `harness::send` starts for another client (a workflow node, a kit, the
  CLI) now records the folder its first turn runs in and its model in the session's
  metadata (`fs_scope.root`, and `model` as `provider::model`), as a console chat and a
  spawned child do. The Chat read "Choose folder" and "Choose model" on such a chat,
  since both lived on the turn record only; keys the session already names are kept,
  and a side chat names no model of its own. A child `harness::spawn` creates records
  its model the same way (its folder already was): the Chat read "Choose model" on a
  child through its whole first turn, until a reply named one.

## 1.13.0

### Added

- **Autocompact** (chat-projects phase 3). A conversation compacts by itself when its
  context passes a number of tokens set globally (`autocompact {mode: "off" | "tokens",
  tokens?, instructions?}` in the configuration, through `harness::chat-settings`), per
  project (`autocompact`, accepted by `harness::projects::create` too) or per conversation
  (`metadata.autocompact`), each `{mode: "inherit" | "tokens" | "off", tokens?}`. The first
  level that is not `inherit` decides; a side chat follows its conversation, a sub-agent its
  project. Writes are checked: `bad_setting`, `bad_tokens` (20,000-2,000,000) and
  `bad_instructions` (over 1,000 characters).
- **The end of a turn** compacts once the last step's billed input (`input + cache_read +
  cache_write`; the snapshot's `total` when the step reported none) plus its output reaches
  the threshold (when it is below the model's `usable`), before the queue drains: the record
  stays `running` with `compacting`, a send queues and runs after it, a Stop abandons the
  summary (`status: "cancelled"`) and only that (a message queued during it still runs),
  sub-agents never do it, and `harness::on-turn-completed` carries the refreshed snapshot.
  `harness::side-chat::open` takes a compacting turn's reply as final;
  `harness::side-chat::summarize` answers `side_chat_busy` while it compacts.
- **Inside a turn** `context::assemble` gets `compaction_budget` (the setting plus
  `max(10 %, 20k)`), `compaction_instructions` and the turn's `provider_options`
  (context-manager 1.3.0). A failed or busy inline attempt drops the budget for the rest of
  the turn; a context-manager without the budget echo runs the turn without it.
- **Contract C on every compaction**: the `compaction` record and `harness::on-compaction`
  carry `trigger` (`command`, `auto`, `inline`, `limit`), `source`, `threshold_tokens`,
  `rule`, `context_before` and `context_after`; inline compactions get a `compaction_id` and
  emit their `completed` phase. The context snapshot gains `autocompact {setting_tokens,
  effective_tokens, cap_tokens, rule}`.
- **The notices say why** a compaction failed, from context-manager's `failure`: "a larger
  context window" only for an input too large, and a usage limit names the account with no
  clock time. After a failure, or a gain under 10 %, the next attempt waits until the
  context grew by another 10 % of the threshold (`harness_autocompact/<session_id>`); a usage
  limit starts no back-off.
- **`harness::autocompact::models`** (the models that ran a turn here in the last 7 days,
  with their limits) and **`harness::autocompact::log`** (the last 50 automatic
  compactions), both internal and denied to agents. Deleting a session drops its back-off
  and its log entries.

### Changed

- `/compact` and `harness::compact` run the summary on the conversation's Claude Code
  account (resolved at the call; a side chat uses its lock's) instead of the global one.

### Rollback

The configuration refuses unknown fields. Once the global autocompact setting holds
anything but its default (a mode of `tokens`, or a size or instructions, which stay stored
while the mode is `off`), a harness below 1.13 does not boot on that configuration: remove
`autocompact` from the `harness` configuration entry before rolling back. The default (off,
with no size and no instructions) is never stored, so an install that never set a size, or
cleared it, keeps a configuration older versions read. The other state it writes
(`harness_autocompact`, `harness_autocompact_log`, `harness_autocompact_models`, and the
new fields on turn records, snapshots and compaction records) is ignored by older versions.
