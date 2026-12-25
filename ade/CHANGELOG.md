# Changelog

## Unreleased

### Changed

- **The new message box shows only what still has to be decided.** One button, "Chat options", lists
  the chat's agent and memory with their values, and the folder and branch where the chat has no
  Context pane. It leads into each and back, and is there only while it has something to list. A
  button of its own is left for the memory while a bank is set, and for the agent while a new chat
  has more than one to choose from or the chat runs another than the default. What can't be changed
  while the agent works is off there and says why. A worker's control that says it is at its default,
  such as the decision model's, is listed there too, and comes back beside the model once that
  changes, or when something is wrong with it. The palette opens it as "Chat options". On a
  phone the "+" sheet is this menu. This is for Settings › Chat › "Rich text composer" only.
- **The permissions are in sight on a phone too.** They stood only inside the "+" sheet. An icon
  beside the "+" now shows the mode, and a tap opens the choice. Each mode has an icon of its own,
  also where a narrow composer on a desktop shows nothing else: a lock for Manual, a shield for
  Auto, a crossed-out shield for Full.
- **The composer says what really holds for permissions.** A chat on Claude Code showed iii's
  "Manual", "Auto" or "Full", which have no effect there: Claude Code has a mode of its own. The
  composer now names that mode in its place, "Skips prompts" when Claude Code asks for nothing. A
  chat on iii with no approval worker connected showed nothing; it now says "No prompts". A click
  leads to the setting, or to the workers page.
- **Folder and branch leave the composer once a chat has started.** The row above the message box is
  there while you choose them, and goes with your first message. It comes back when that message
  was refused, and when the folder is gone or can't be reached. Afterwards both are in the
  Context pane under Project ("Change folder…", and the branch), in a phone's chat settings, and in
  the palette as "Change folder" and "Change branch". With the Project section hidden, the composer
  has a folder button instead.
  To keep the row as it was: Settings › Chat › "Keep folder and branch above the composer", or
  "Always show above the composer" in the pane's folder menu.
- **The model's name stays readable in a narrow composer.** The decision
  model and memory are icons there. The permissions and the agent fold earlier than before, one
  after the other, and then what stands beside the model's name.
- **The `/` menu lists everything at once, best match first.** In a chat with Claude Code, Codex or
  another agent it has the agent's own commands and your skills; before, it had only the first. The
  exact name comes first, then names that start with what you typed, a word inside a name, a part of
  one, a close spelling, and descriptions last; accents don't matter, and what can't run now is at
  the end. Behind other words it offers
  only skills, the one thing that works there. It opens with what it already knows, says when nothing
  matches or a list could not be loaded, and a list that lands late no longer moves the highlighted
  row. A skill in a draft from before a reload is attached again instead of going out as bare words.
  Each skill says where it comes from: this project, you, a worker or a kit (needs an
  iii-directory whose rows have `source`). `/Compact` works like `/compact`, and `/compact` with
  files attached keeps them and says why it did not run.
- **One picker for the harness, the model and its options.** The composer's model button opens
  T3 Code's model picker, on iii's harnesses and models: favorites and harnesses down the side,
  their models beside them, and the effort, speed and other options of the current model next to
  the list. It keeps its size, searches all harnesses and works by keyboard alone. It says what a
  switch of harness does to the chat before you click, and why something can't be changed. The
  separate harness button is gone.
- **"Manage models" is gone.** What is left of it is **Providers**: who serves iii's models, their
  settings and adding one. It opens from the picker's +, Settings and ⌘K. A model you never use can be
  hidden from the picker in its provider's settings, or for another harness in Settings › Harnesses. xAI's notice about its
  last model lookup stands in xAI's settings.
- **Personal details are covered until you point at them.** The email, username, organization and
  account ID of a sign-in, IP addresses, and the address of an engine on another machine show made-up
  text under a blur; the real text is not in the page. Point at one to read it; a click or a tap
  keeps it shown. Tooltips and the raw output of the engine's worker lists no longer name them, and
  the button that opens a Claude Code sign-in is no link any more, since a browser shows a link's
  address with the email in it.
- **A long reply costs less while it is written.** Blocks that are finished keep what was drawn; only
  the last one is read again as text arrives.
- **Traces asks the engine for nothing while its pane is covered.** Behind another tab of its pane,
  or in a phone's hidden column, it went on reading the list, the strip and the open trace up to
  once a second. It keeps what it shows, and catches up once it is back if anything changed. The
  open trace is no longer read in a hidden browser tab either.
- **A new workspace opens with the chat alone.** Traces no longer opens beside it by itself; it is
  still in the pane menus and the command palette. A saved layout stays as it is. A
  console whose layout was never changed has none saved, so it opens with the chat alone too.
- **One set of logos.** A harness, the service behind it and its models show the same logo in the
  same colours in the composer, the chat, the sidebar, the pickers, Settings and setup. Codex was a
  blue cloud in one place and OpenAI's mark in another. The logos are T3 Code's, and the ACP
  registry's for other agents; they ship with the console, which never loads one from the internet.
  In the sidebar an agent the console doesn't know shows the logo it brings instead of a letter.
  In a reply's header the model's logo now stands beside the model's name. The console serves
  their notices at `/NOTICE.txt`.
- **A row in the chat says what happened in the worker's words, and links to the thing.** A
  renderer's `rowSummary` title now leads over the agent's description, which moves to the line under
  it, and may name a chat, a file, a worker's page or a web address to click (`link`). A failed call
  whose summary has no line of its own keeps its reason. `@iii-dev/console-ui/row-words` gives a
  worker the state of a call (declined and stopped included) and the sentence for it.
- **A call the turn left without a result no longer wears a green tick.** It says "No result: the
  turn ended first". One that ended while the chat was closed or offline is known to be over and
  loads its result when opened. A refusal by a rule or the chat's policy reads as declined.
- **A chat's row says in words what the chat does.** Where its age stood: "Working 3m",
  "Waiting 1m", "Approval", "Input", "Failed", or "Done" for a reply not read yet; at rest the age
  stays. Approvals and questions come from the harness's Needs-you index
  (`harness::needs-you::list`), one read for the whole list. Colour is for status only, so a chat
  that merely waits on an observer or a sub-agent is grey, not amber, and compacting is blue like
  other work. The minutes count from a start the page heard: after a reload a running chat says
  "Working" until its next turn.
- **A permission mode this console may not change says so.** When approval-gate refuses a change,
  a notice above the composer gives its reason and the picker shows the mode that holds; it went
  back without a word. When the gate's `deciders` don't name the console, the mode is shown with a
  lock and the reason, and no choice is offered. An older gate doesn't say so beforehand.
- **The Console proves it changes secrets for the person.** The `/ws` proxy adds the `secrets`
  worker's manager token to the page's `secrets::set`, `access`, `import` and `delete` calls. A
  `secrets` worker from before the token gets the calls unchanged. Update the ADE before
  `secrets`: with an older ADE, a newer `secrets` refuses to store a key from the Console.
- **A reply shows the reply.** The agent and model head a reply only where either changes, no longer
  a first one the composer already speaks for, and by name ("Codex", "GPT-6.0 Astra") instead of by id. Under a reply are copy and the time, on hover or keyboard focus and always on a
  touch screen. How long the turn worked moved to its first batch of calls ("Worked for 39s").
  Gone: the side chat button (select text, or New under Sidechats in the context pane), "Download
  as Markdown", the ⋯ menu, the changed-file chips (the calls and the context pane's Changes name
  the files) and the words "beginning of conversation".
- **A mentioned chat shows its title as it is now.** Rename a chat and every `@session` pill and
  its preview card say the new name at once, in every open tab; delete it and the pill stops being
  a link. Before, a pill kept the title it had read until it was drawn again. A title that is
  cleared goes away too, also in the chat list, where the old one stayed until a reload.
- **Chats have no description any more.** Conversation details no longer edits one, its recent ones
  or "Let the agent keep it up to date", and the command palette shows and searches a chat's name
  only. Names work as before, and a chat that has a description keeps it in the store, unread.
  "Session descriptions" stays in Settings only on a harness that still writes them, to turn that
  off.
- Opening the console no longer installs `voice` in the background. Click the
  microphone in the composer to install it and start dictation.
- **Diagrams draw much faster, in the ADE's own colours.** Mermaid sources are drawn with
  `pele` instead of `mermaid`: the text stays the same, the pictures look a little different. A
  theme switch recolours a diagram in place, without drawing it again or moving the page. A formula
  (`$$…$$`) in a sequence diagram now shows as its text, and a node's `img` is never drawn.

### Added

- **Say it, and the skill comes along** (rich text composer). "babysit this PR" lights up when a
  skill lists `babysit` as a phrase, and the message takes the skill with it, as if you had picked
  it from the `/` menu. The words show the skill when you point at them or tap them; Escape in them
  takes it back. A phrase of a kit's, a worker's or a project's skill is only offered, with a dotted
  line, until you press Tab or click. Pasted text, quotes and code never light up. Settings › Chat
  has the switch. Needs an iii-directory that answers `phrases`.
- **`/goal` lets the agent go on until something is reached.** `/goal all tests pass` sends that as
  your message, and after each turn a small model reads whether it is met. If not, the next turn
  starts by itself, at most 25 times. A line above the composer shows the turn, the time, the checks
  and what they cost, with Pause, Resume and Clear; Stop ends the goal too. It waits for your answer
  to a question or a permission, and says why when it pauses. "Try again" after a failed turn lets
  it go on. The turns it starts are marked "Goal · turn 2 of 25" in the chat, not as your messages.
  It needs a harness worker with `capabilities.goal` and the `writing` worker; with an older harness
  the menu says so. Claude Code and other agents keep their own `/goal`.
- **Workers bring commands of their own.** A function with a `command` in its metadata is in the
  `/` menu while its worker runs, with the worker's name beside it. It gets what you write after
  the command and answers with words for the composer, which you send yourself, or a line in the
  chat. When iii, the chat's agent or another worker has the same name, it is written
  `/worker:name`. How to add one: the skill `ade/commands`.
- **`/clear` starts a fresh session in the same chat.** After it a line above the composer says that
  your next message starts one; its X keeps the current session. Then "New session" stands in the
  chat: everything above it stays on screen, and the agent sees none of it. Files and skills you
  attach go with that next message, and a handover to a new chat tells only what is below the line.
  It needs a harness worker with `capabilities.clear`; with an older one the menu says so, and a
  typed `/clear` is never passed on to the agent.
- **`/side` and `/model`.** `/side why is it red?` opens a new side chat, asks there and shows it,
  while this chat goes on, also in the middle of a reply; files go along, and `/btw` does the same.
  `/model` opens the model picker, also behind other words, and leaves the draft alone;
  `/model opus` opens it on what that finds, and Enter takes the first. Where one
  can't run, the menu shows it greyed with the reason; typed anyway, it says the reason and your
  words stay in the composer. They take the place of an agent's own command of the same name, such
  as Claude Code's `/model`, which the console doesn't follow.
- **A star on every model.** A click on it makes the model a favorite, or takes that away. There
  is no limit of five any more. A favorite belongs to the harness it was starred in; the ones you
  already have stay, and are shared by every harness that offers the model.
- **Open in VS Code, Cursor or Zed, always in reach.** The chat header has a button that opens the
  chat's folder in your preferred editor, the one you picked last. Its menu and the
  context pane's folder menu list all three; the palette has the preferred one. The key is ⌃⌘O on a
  Mac and Alt+Shift+O elsewhere. In VS Code and Cursor a folder opens in a window of its own instead
  of replacing the last one; Zed follows its own setting.
  chat's folder in your preferred editor, the one you picked last. Its menu, the context pane's
  folder menu and the palette have it too; the key is ⌃⌘O on a Mac and Alt+Shift+O elsewhere. A
  folder opens in a window of its own instead of replacing the last one.
- **Your editor opens files on another machine over SSH.** Set the SSH host under "Editor
  settings…" in the same menu. When the engine's address is another machine, the first open asks
  for it. VS Code and Cursor need their Remote SSH extension.
- **A chat with something unsent in its composer says so in the list,** with a pen and a light
  yellow tint. The open chat isn't marked.
- **A chat you wrote but never sent stays in the list.** It leads the list in yellow, with its first
  words, and survives a reload with its text, files and settings. New chat always gives a fresh one.
  The X on its row discards it, with five seconds to undo.
- **Undo in the chat list.** Pinning, unpinning and archiving a chat or a project can be taken back
  for five seconds, with Undo at the end of the list or Cmd+Z (Ctrl+Z).
- **How much of the agent's work a chat shows.** Settings › Chat › "Detail in chats": Show all (as
  before), Hide successful, Hide all, or Zen, which leaves your messages and the final reply.
  Approvals, questions and failures show at every level. One line per turn says how many steps are
  hidden and shows them, a jump to a hidden message opens its turn, and the waiting line says when
  the agent works on something hidden. The choice is kept per browser.
- **A batch counts every failure.** "1 failed" now includes a command that exited nonzero, was
  killed or timed out, and a failed call whose result the page left out.
- **A star on every model.** A click on it adds the model to the favorites or takes it out, in the
  model menu, its search, the phone's list and Manage models. There is no limit of five any more, and
  the phone's list shows the favorites first. No row moves while you star: the favorites are up to
  date the next time the picker opens. A favorite belongs to the harness it was starred in; the ones
  you already have stay, and are shared by every harness that offers the model. Until you star
  something the menu opens on all models instead of five it picked itself.
- **A chat in Claude Code, Codex or another agent takes the name its agent gives it.** The first
  words stay as its title only until then (`title_by: "client"`).
- **A chat that only reads says so.** An investigation of Sentinel's is held to the functions it
  was opened with, whatever is typed in it. The line above its composer says "This chat only reads.
  Open a new chat to change things." (session metadata `held_to_reads`, the
  chat's own id, so a fork doesn't say it).
- **An ACP agent's mode and its other options in the composer.** For a harness that serves
  acp-client's options functions, a pill after the memory picker names the mode the agent is in
  ("Auto review · Plan") and opens a menu of its modes with the agent's own descriptions, its
  other lists and its switches. The choice belongs to the chat; picking the mode it is already in
  counts as a pick. A line says what happens to permission requests ("acp-client allows every
  request in this chat. Pick a mode to be asked." or "This chat shows you each request."), and
  while a turn runs that a change takes effect with the next message. "Use the settings' default"
  shows once the chat has a choice of its own. A value the agent no longer offers reads as such.
  On a phone the same content is the Mode page of the chat settings sheet. The pill folds to its
  icon in a narrow composer and stays usable while a turn runs.
- **Skip permission prompts in Claude Code** (project `claude-code-skip-permissions`, contract §5).
  Settings › Chat has a "Skip permission prompts" switch under "Claude Code accounts", and the
  Claude Code provider's own screen (Providers › Claude Code) has the same switch after
  its accounts, shown even without tmux: on, the Chat's Claude Code conversations run with
  `--dangerously-skip-permissions` (`harness::chat-settings` `claude_code.skip_permissions`).
  Turning it on asks first ("Skip permission prompts?", Cancel or Skip prompts); turning it off
  applies at once; it follows `harness::chat-settings::on-changed`, so another device's change
  shows live. A refused change puts back that one key (not the other settings) and says why until
  the value moves on; with quick toggles only the latest change's answer counts. The project dialog
  (new and edit) gains "Permission prompts" beside the Claude Code account: Default (Ask) or Default
  (Skip), naming the global value, Skip or Ask, saved as `skip_permissions: {mode}` with
  `harness::projects::create|update`; choosing Skip asks with the same confirmation scoped to the
  project. A project stored before the field reads as Default; one whose stored mode can't be read
  reads as Ask (fail closed, D10). Both show only where the
  harness reports `claude_code` in its chat settings and the engine has the `claude-code` harness
  (D8). A project's `bad_setting` lands where its `field` points: `skip_permissions` under
  Permission prompts, `autocompact` under Auto-compact, anything else under the form. The switch is
  in settings search.
- **A switch for ACP version 2 with Codex** in the acp-client settings form (`protocol_v2`, on by
  default): off makes the built-in Codex speak version 1, as every other agent does.
- **The background tray is back, fed by the conversation's harness** (tech-specs/2026-12-chat-harnesses
  H26). Workers #2216 removed it with acp-client's `acp-client::background::*`, its only source. The
  tray above the composer, the chip on a call that started a shell, the live card under a Monitor
  call and the item view (output, events, Stop, "Show in transcript") return unchanged in looks and
  words; they now read `<harness>::background::{list, read, stop, on-changed}`, the same wire
  acp-client 0.1.9 had, with the ids built from the conversation's harness (`claude-code::background::*`
  for Claude Code). The tray turns on only when the harness's `harness::harnesses::list` row declares
  `capabilities.background: true` and the engine's catalogue (read with `include_internal`) has all
  four functions; `on-changed` is observed filtered on the session (`input.transcript_session_id` in
  a sub-agent's transcript), as before. Any other harness, an older engine, a draft or a side chat
  shows nothing. Claude Code's ACP continuation, also removed by #2216, stays removed.

### Fixed

- **A pinned chat stays in the list, however old it is.** Pinned was built from the sessions the list
  had read, so a pinned chat left it once 200 newer ones were there.
- **The chat list goes on past the newest 200 sessions.** It ended there, sub-agents and side chats
  counted, and nothing said that there were more. Scrolling down near its end now reads the next 200,
  and "Show older chats" does where the list is too short to scroll. A project whose chats are all
  older says "No recent conversations" until they are read.
- **Search finds a chat however old it is.** The palette asked session-manager, which reads every
  conversation, and then dropped each answer that was not among the 200 sessions the sidebar had
  loaded: "No results" for a chat that is there. An older chat now shows with its matched line and
  opens like any other, among the best 100 matches (30 before). Conversations archived with
  `session::archive` and side chats stay out, as before. A search also no longer starts over with
  every token another chat streams.
- **A chat picked in the palette opens in the workspace the palette switches to**, and so does "New
  chat". A chat page there went back to the chat it had shown last. "New chat" also stays while a
  chat picked before is still being read.
- **A call that waits for your approval is one row again.** When its approval and its entry in the
  transcript arrived at the same moment, it showed twice: once as still running, once with the
  buttons. It also did in a chat open in two places, and after a re-read of the transcript, which
  could lose the buttons instead.
- **A reply no longer loads a picture from another site by itself.** `![x](https://…)` in any text the
  ADE draws as Markdown (a reply, a tool's result, a diagnosis, a Markdown file's preview, a worker's
  page) became an `<img>`, so an agent talked into writing one sent whatever the address spelled out
  to that site. The picture is now the file chip with its host beside it and, once the reply is
  written, a "Show picture" button; nothing is asked of the host before the tap, on hover neither, and
  the tap loads that picture only.
  A picture of the ADE's own origin, `data:` and `blob:` show as before. The address decides, as the
  browser reads it: `//host`, `https:/host`, `name@host` and another port are other origins. A signed
  storage link is one too.
- **A Mermaid diagram no longer loads anything from another site.** A node's `img`, an actor's `icon`
  and `url()` in a style or in `themeCSS` were fetched while the diagram was drawn, though the
  finished one never shows them.
- The ADE's pages tell the browser not to look up the hosts of their links at rest
  (`X-DNS-Prefetch-Control: off`); Firefox still does on hover.
- One Mermaid diagram with a theme colour Mermaid can't read no longer makes every later diagram show
  its source until a reload.
- The sign-in window of an ACP agent says that the agent's own command can close by itself once the
  agent is signed in, and to quit the command if it stays open after that. With acp-client's change that stops
  such a command, a person no longer has to quit one that stays open, as pi's terminal does after
  `/login`; an older acp-client, or a command whose screen does not change, still needs it.
- A message with only a picture or a file is sent without an empty text block, which made
  Anthropic refuse every later turn of the conversation.
- The context pane names a sub-agent once when its title is its display name.
- In a conversation opened again, the row of an ACP agent's tool call or sub-agent has its name
  while its result is not fetched yet. It showed the function id and the raw arguments until it was
  opened. A row whose arguments are not fetched either still shows the function id.
- A sub-agent renamed after it started, by itself or by you, shows its new title in the chips
  above the composer, on its card and on its task. They kept the name it was spawned with.
- **The setup wizard no longer blames the key when listing the provider's models fails.** A provider
  rejects a key by answering with no models; when its `refresh_models` fails instead
  (`provider/upstream_unavailable`), the Connect a model step said "returned no models for this key"
  all the same, and sent the person to paste a key that was fine. With no HTTP answer
  (`models fetch failed: …`: no network, a proxy, TLS) it now says "Could not reach <provider> to list
  its models: <the provider's error>" and to check the machine's connection; when the API answered with
  an error (`models fetch http 429 …`), "<provider> did not list its models: <the error>" and to try
  again in a moment.
- Chat waits for the Harness worker to connect after installation and clears a
  previous installation error when the worker connects from outside the console.
- **The ADE answers a host name only when it is listed.** Every route now refuses a request whose
  `Host` is not an IP address, `localhost`, a name under `localhost`, or the host of an origin in
  the new `allowed_origins` setting (seed file or stored `console.allowed_origins`, which applies
  without a restart). The engine sockets also admit a browser upgrade only from an `http` page of the ADE on
  such an address, or from a listed origin. Before, a page that re-pointed its own name at this
  machine (DNS rebinding) was same-origin with the ADE and could drive the engine through `/probe`
  and the sockets, and the sockets did not compare the scheme. The dev server's `/ws` proxy now
  drops the page's `Origin`, as the binary's proxy does. **Upgrade note:** an ADE opened under a
  host name (a reverse proxy, a MagicDNS or `.local` name, an `/etc/hosts` alias) answers `403`
  until that page's origin, such as `https://console.example`, is in `allowed_origins`. That
  includes a `tailscale::share` link: list its `https://<node>.ts.net` origin.
- **A global account switch that waits names the Chat conversations it waits for.** tmux 0.4.0
  also waits for Claude Code background sessions at work on the new account's folder (the Chat's
  conversations pinned to it), which the banner over the account cards and the limit card counted
  as nothing ("when the windows pinned to it finish their turn"). It now reads
  `waiting_for_sessions` and `sessions_error` from `tmux::accounts::global`'s answer and
  `pending_global`: one conversation is named in the line ("when "Fix the login"
  (/home/dev/acme-web) finishes its turn", "gets your answer and finishes its turn" while it waits
  on a permission), more are counted with a line each (`"Fix the login" · /home/dev/acme-web ·
  working`), and a listing that failed says "Claude Code couldn't tell whether its conversations
  on Work are busy." with tmux's reason beneath it, small (and as the line's tooltip), never as
  the sentence. A switch that waits for nothing it can name says "Switching to Work shortly."
- **Chat lines written almost together no longer swap places.** Two entries stored a few milliseconds
  apart (an agent's notice and the empty-turn line, a burst of imported messages) could show in the
  wrong order until a reload, because the chat listed them as their events arrived. It now follows
  the stored order.
- **A direct call's card shows its description again.** An `agent_call` model sometimes calls
  the target by its own name with the wrapper's arguments (`coder::read-file` with
  `{description, payload}`); transcripts written before the harness recorded such a call as
  `agent_call` keep it that way, and its card named the function with `{description, payload}`
  under ARGUMENTS. The card now shows the description in its header and the payload as the
  input. Arguments count as that envelope only when their keys are some of `description`,
  `payload` and `namespace`, `payload` among them, and the payload is an object or strict JSON
  text holding one object and nothing else, with no `_partial`, `_raw` or `_invalid` mark, which
  is what the harness dispatched; a call the harness refused (any other payload), the harness's
  own tools (`harness::todo`, `harness::set-description`), `submit_result` and a function's own
  arguments are left alone. The transcript does not say which exposure a turn ran in, so in
  native exposure a function whose own arguments are exactly `{payload}` or `{description,
  payload}` with an object payload shows that way too; the ADE sends `agent_call` itself.
