# Changelog

## Unreleased

### Changed

- Switching a conversation to a model the router no longer lists is refused while
  `context-manager` only remembers its limits, as it is for one it knows nothing about.
- **A chat's row shows its pull requests and issues.** A badge for the pull requests and one for the
  issues, with the number of the one that is linked or how many there are, in the colour of their
  state. One opens its page; several open their list. Resting on the row names the pull requests,
  and Customize in Settings moves or hides both badges. One-line rows show the issues only. An
  engine that keeps no links shows none.
- **Archive in the chat list archives the chat, on every device.** It only filed the chat in that
  browser. Archive, Unarchive and Undo now go through `session::archive` and `session::unarchive`, and
  the Archived section shows what any device archived, the last one first. A chat that works, or whose
  sub-agent does, can't be archived; one that waits for you asks first, and the folded section says
  when a chat in it waits. Writing in an archived chat brings it back. What a browser had filed by
  itself stays there: a line in the section counts it and offers to archive it everywhere. Archived
  projects are still per browser. A session-manager without the two functions: as before.
- **What you attached stays in your sentence.** In a sent message a picture's or file's chip stands
  where you put it, by its name. One tap on a picture's opens it. Before, all chips moved to a row
  above the words. The same after a reload and in a fork.
- **Pictures reach the model where your sentence names them.** Each picture now goes right where its
  chip stands, and two files of one name are told apart: the second `image.png` is `image-2.png`.
  Before, the pictures went after the text in the order you added them: paste one, put another in
  front of it, and the model took each for the other.
- **The message box has four things in its row instead of up to twelve.** "+", the model,
  the permissions, and at the end the microphone or Send. What this chat has changed stands there by
  its name ("Memory: work", an agent other than the default, "Full"); at its default it is behind
  "+", with files, commands and skills. The palette opens that list as "Chat options". What can't be
  changed while the agent works is off there and says why. A worker's control that says it is at its
  default, such as the decision model's, is listed there too. Who serves the model, and how it is
  paid for, is the last line of the model's picker.
- **The microphone and Send share one place.** The microphone is there while the message is empty,
  Send once it isn't. "Dictate" behind "+" speaks more into words that are there already, and
  installs `voice` where it is missing.
- **On a phone the message box is one line while you read.** A tap on it opens it. It folds again
  with a tap in the conversation, or when you scroll it without writing, never while something is
  in the box.
- **The permissions are in sight on a phone too.** They stood only inside the "+" sheet. An icon
  in the message box now shows the mode, and a tap opens the choice. Each mode has an icon of its own,
  also where a narrow composer on a desktop shows nothing else: a shield for Manual, one
  with a check for Auto, a crossed-out one for Full.
- **The composer says what really holds for permissions.** A chat on Claude Code showed iii's
  "Manual", "Auto" or "Full", which have no effect there: Claude Code has a mode of its own. The
  composer now names that mode in its place, "Skips prompts" when Claude Code asks for nothing. A
  chat on iii with no approval worker connected showed nothing; it now says "No prompts". A click
  leads to the setting that decides, the project's or the general one, or to the workers page.
- **Folder and branch leave the composer once a chat has started.** The row above the message box is
  there while you choose them, and goes with your first message. It comes back when that message
  was refused, and when the folder can't be reached. A chat keeps the folder it was
  started in; one that was started without gets a folder once, in the Context pane. The pane says
  which it is, under Project, and has the branch; "Change branch" in the palette leads there.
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
- **Traces asks the engine for nothing while its pane is covered.** Behind another tab of its pane,
  or in a phone's hidden column, it went on reading the list, the strip and the open trace up to
  once a second. It keeps what it shows, and catches up once it is back if anything changed. The
  open trace is no longer read in a hidden browser tab either.
- **A new workspace opens with the chat alone.** Traces no longer opens beside it; it is still
  in the pane menus and the command palette. A saved layout stays as it is. A
  console whose layout was never changed has none saved, so it opens with the chat alone too.
- **The way to an answer is one line.** Once a turn is over, its thoughts, calls and words in
  between stand behind "Worked for 9s" above the answer; a click shows them. What needs you stays in
  sight: an approval, a question, a failed call, a card such as a sub-agent's or a picture, and a
  turn that failed. A turn you were reading, or opened a call in, stays open.
- **What the agent did reads as quiet lines.** One call is one line without a card around it; several
  are a line that opens to their list. A long list stays about ten lines high and scrolls by itself.
  What waits for your approval keeps its card, so it stands out.
- **The chat is easier to read.** Text, headings, lists, tables and code have T3 Code's sizes and
  spaces, and what belongs together stands together. Text follows the size set in the browser.
- **Code wraps** instead of running out of the block, with a button per block to switch it off.
  The language and the buttons stay in view while a long block scrolls by.
- **A long message of yours folds** to its first lines, with "Show full message" to open it.
- **On a phone, pulling the conversation down puts the keyboard away.** It covered half of what one
  wanted to read back. The draft stays.
- **On a phone, Return starts a new line, and the send button sends.** With the default
  send key Return sent, so half-written messages went out. A keyboard attached to a phone or tablet
  still follows the send key chosen in Settings.
- **On an Android phone, Back closes what is open.** The topmost picture, dialog, sheet, menu or
  sidebar drawer goes first, and the page stays; Back left the page before. Settings keeps its own
  steps back. The traces page's menus and dialogs don't do it yet.
- **A phone's keyboard leaves names, commands and addresses as typed.** The one-line field
  the console and the worker pages share no longer starts with a capital or gets corrected: `npx`
  became `Npx`, and the command failed. Answers, notes and other sentences keep both.
- **A chat's header shows a sign only when it says something.** An empty chat has no context meter;
  it appears with the first message. The status dot shows while the chat works and after a turn
  failed; an idle chat has none. Screen readers still hear every change.
- **The chat list starts with one row:** Search, the view options and New chat. The first chat
  stands right below it, where three rows and a heading were. "New project" (or "Add folder") and
  "Import chats" are the last rows of the view options.
- **One set of logos.** A harness, the service behind it and its models show the same logo in the
  same colours in the composer, the chat, the sidebar, the pickers, Settings and setup. Codex was a
  blue cloud in one place and OpenAI's mark in another. The logos are T3 Code's, and the ACP
  registry's for other agents; they ship with the console, which never loads one from the internet.
  In the sidebar an agent the console doesn't know shows the logo it brings instead of a letter.
  In a reply's header the model's logo now stands beside the model's name. The console serves
  their notices at `/NOTICE.txt`.
- **A permission mode this console may not change says so.** When approval-gate refuses a change,
  a notice above the composer gives its reason and the picker shows the mode that holds; it went
  back without a word. A change that got no answer may still be stored, so the mode is read again for
  five minutes. Until the gate has said which mode holds, the picker says "Loading"; it showed
  "Manual" while the first read ran and after it failed. When the gate's `deciders` don't name the console, the mode is shown with a
  lock and the reason, and no choice is offered. An older gate doesn't say so beforehand.
- **A chat's row says in words what the chat does.** Where its age stood: "Working 3m",
  "Waiting 1m", "Approval", "Input", "Limited", "Failed", or "Done" for a reply not read yet; at rest
  the age stays. "Limited" is a used-up usage limit (`status_failure` of the session, from a
  session-manager and harness that write it; "Failed" from older ones). Resting on the row says when
  it resets, and the sub-agents above the composer and in the details say "limited" too. Approvals
  and questions come from the harness's Needs-you index
  (`harness::needs-you::list`), one read for the whole list. Colour is for status only, so a chat
  that merely waits on an observer or a sub-agent is grey, not amber, and compacting is blue like
  other work. The minutes count from a start the page heard: after a reload a running chat says
  "Working" until its next turn.
- **"Needs you" in the chat list,** in indigo and with T3 Code's icon, for a chat that waits for
  something only you can do ("Wake the Mac"). It stands apart from "Working" and "Waiting", and an
  approval or a question comes first. A sub-agent's shows on its main chat too. Needs a harness with
  `harness::waiting::needs-person`.
- **Chat rows show the project, the harness and more.** A chat's row is a card with its project and
  status above the title and the harness that runs it beside it. After a handoff the earlier ones
  stand greyed out behind it, from a session-manager that remembers them (`earlier_harnesses` of the
  session); from an older one only the present harness shows. A bottom line opens when there is
  something for it, such as sub-agents at work.
  A chat without a project, or under its project's header, names its harness there instead, and its
  model where iii runs every chat. So the status always stands over the title, which has a line of its
  own.
  Resting the pointer on a row shows the whole title, the folder, the model, the agent and what the
  chat does. Files dropped on a row go to that chat's composer, a right-click opens its menu, and
  pin and archive are one click away while the pointer is on it. "Failed" goes once the chat was
  opened, as "Done" does. A row of one line has archive and the menu, which pins, unpins and discards
  a draft there, so that a click on its middle always opens the chat.
  Under a project's header the project is not repeated; sub-agents keep one line. "Rows" in the
  list's view options goes back to one line per chat ("Compact"): the status stands beside the title
  there, sign and word. A sub-agent's row has the sign alone. The words replace the dot glyph.
- **A row in the chat says what happened in the worker's words, and links to the thing.** A
  renderer's `rowSummary` title now leads over the agent's description, which moves to the line under
  it, and may name a chat, a file, a worker's page or a web address to click (`link`). A failed call
  whose summary has no line of its own keeps its reason. `@iii-dev/console-ui/row-words` gives a
  worker the state of a call (declined and stopped included) and the sentence for it.
- **A call the turn left without a result no longer wears a green tick.** It says "No result: the
  turn ended first". One that ended while the chat was closed or offline is known to be over and
  loads its result when opened. A refusal by a rule or the chat's policy reads as declined.
- **The Console proves it changes secrets for the person.** The `/ws` proxy adds the `secrets`
  worker's manager token to the page's `secrets::set`, `access`, `import` and `delete` calls. A
  `secrets` worker from before the token gets the calls unchanged. Update the ADE before
  `secrets`: with an older ADE, a newer `secrets` refuses to store a key from the Console.
- **A new chat's message box has one quiet row under it,** on a phone too, as in T3 Code: the
  machine when there are several, "Current checkout" or "New worktree" where a chat can have one of
  its own, the branch, and the permissions. The folder's strip above the box
  is gone there, since the headline names the project, and the permissions are back in the box with
  the first message. The empty box says what it takes: "Ask anything. @ files, $ skills, / commands".
- **A new chat asks what to build in the project.** "What should we build in shop?" replaces the
  logo, the headline and the line under it. The project's name opens the project picker, on a phone
  too, and "or start without a project" stands under it. The composer starts a little over the
  middle and keeps its place whatever appears under it.
- **A chat whose folder is gone stays where it is.** Opening it, or sending in it, used to move it to
  the default folder, and the next message then worked there. Now nothing is sent, the text stays in
  the composer, and a notice above it offers "Check again", "Choose folder" and "Go on without a
  project". A folder that is back is noticed at the next message. A new chat still starts in the
  default folder when the one it was given is gone, and now says so. Messages that were already
  queued are the harness's and still run.
- **A reply shows the reply.** The agent and model head a reply only where either changes, no longer
  a first one the composer already speaks for, and by name ("Codex", "GPT-6.0 Astra") instead of by id. Under a reply are copy and the time, on hover or keyboard focus and always on a
  touch screen. How long the turn worked stands on the line
  above the answer, and on its first batch of calls where a turn has no such line.
  Gone: the side chat button (select text, or New under Sidechats in the context pane), "Download
  as Markdown", the ⋯ menu, the changed-file chips (the calls and the context pane's Changes name
  the files) and the words "beginning of conversation".
- Opening the console no longer installs `voice` in the background. "Dictate"
  behind the message box's "+" installs it and starts dictation.
- **Pages show their data sooner with many workers installed.** The console read every function the
  engine has several times while a page opened, 3 MB each time with 7,000 functions, and the page's
  own data waited behind it. It now asks for the few functions it needs. The whole list is read
  when somebody opens the `@` menu or the palette, and once for the Traces pane, after the page has
  loaded.

### Added

- **Settle a chat.** The check on its row, its menu or the command palette says that it is done. It goes to
  "Settled" at the end of the list, folded, the last one on top, on every device; its files and its
  history stay. Writing in it opens it again. One that still works stands in its place, "Settles when
  it’s done" with "Keep open", and folds away after its turn. An open one says "Settled · Reopen" above
  the message; looking at it changes nothing. Undo takes it back. A pinned chat has to be unpinned
  first, and one that needs you dealt with. Archiving is in the menu now. Needs a session-manager with
  `session::settle`; with an older one nothing changes.
- **A folded project says when a chat inside needs you.** Its heading shows the most urgent status
  of its chats with the symbol their rows use, and its card on hover the word: a question, an
  approval, a limit, a failure, work. So do folded folders and groups. Folded days and harnesses,
  and "N more" for the chats it hides, show it, too. An archived project says it when a chat in it waits for you. A heading's name has
  the whole line now: its buttons take their room only under the pointer.
- **A Working section, if you want one.** "Working section" in the list's view options moves the chats
  at work into a folded section below the others, the one you wrote to last on top. A chat comes back
  two seconds after its turn, so the list stays still between two turns, and at once when it needs you
  or failed. Pinned and snoozed chats stay where they are, and a chat that only waits for an observer
  is not at work. Off at first; needs a harness with the Needs-you index.
- **A chat at its usage limit says when it carries on.** Where it goes on by itself once the limit is
  back, its row says "Waits until 23:00" in grey instead of "Limited", and resting on the row says it in
  full. It counts as a chat at work for the Working section, and a snooze holds, since nobody is needed.
  Until the time is known it says "Waiting". A sleeping chat that stops at its limit does not ring.
  "Carry on after a usage limit" in Settings › Chat turns that on or off. Needs a harness with
  `harness::usage-limits::list`; with an older one the row says "Limited", or "Failed", as before.
- **Groups of chats, made by you.** "Add to group…" in a chat's menu puts it under a heading of your
  own, whatever its project; a chat is in one group at most, and neither its folder nor its account
  changes. Drag a chat onto a heading or between the chats of a group to add it, anywhere else to take
  it out; with a finger the menu does it. A group has a name, letters or an emoji, and a colour. Groups
  lead the list in the order you give them, by drag or in their menu, on every device, and don't move
  when their chats work. Folded, a heading shows what is most urgent inside. Its menu starts a new chat
  in the group, pins, snoozes or archives the chats under it, and ungroups them. One pinned chat brings
  its group under Pinned, and its heading stays in sight there while one of its chats needs you.
  Leaving, ungrouping and the last chat's leaving can be undone; a chat that another device put
  elsewhere since stays there. Two devices never write over each other: the second one sees what
  changed first, or that the group is gone. Needs a session-manager with `session::groups`.
- **Snooze a chat.** The clock on its row, its menu or the command palette puts it aside for an hour,
  until this evening, tomorrow, next week, a time of your own, or until you wake it. It stands under
  "Snoozed" at the end of the list, folded, the first to wake on top, and comes back to its place by
  itself, on every device. It comes back early when it needs you: an approval, a new question or a
  failure. A turn that merely ends leaves it asleep, and a question that was open before stays put
  off. Undo gives an earlier time back, unless the chat needs you by then or was changed elsewhere;
  with the list out of sight it is above the message. Snoozing the open chat goes on to the next one;
  a sleeping chat you open says how long is left, with "Wake now", and does not ring when its turn
  ends. "Woke" stays on a row until you open the chat. Needs a session-manager with `session::snooze`
  and a harness that wakes a snoozed chat when it needs you; with older ones nothing changes.
- **"Add project" is T3 Code's screen, a page of the command palette.** The chat list's menu, ⌘O, the
  palette and Settings all lead there. "Local folder" is browsed with the keyboard: Enter goes in, Tab
  completes, ⌘Enter or Ctrl+Enter takes the folder, and one that isn't there is made on request. It
  opens a chat in the project. A new project from a name, a Git address, GitHub and GitLab are listed
  too, and say that they come with the next update until the harness and the `ide` worker have what
  they need. "Edit project" still sets the colour, more folders and accounts.
- **The folder picker works with the arrow keys.** They walk from the search field through the
  folders and back, and Enter takes the first match.
- **A new chat can get a git worktree of its own.** Settings › Chat › "New chats in their own
  worktree" (off by default), or a project's own choice in its dialog. The first message makes the
  worktree beside the repository, on a new branch from the newest commit of the default branch, and
  the chat works there, in the same subfolder. A line in the chat names the folder and the branch,
  and says when the remote could not be reached or local commits stayed out. The message shows at
  once, with "preparing worktree"; Stop ends the wait and gives it back. If making the worktree
  fails, nothing is sent and the text goes back into the composer. A folder that can have none is
  used as it is, and the chat says why, unless it is in no git repository at all. The worktree does
  not become the next chat's folder, and the chat stays in its project. Needs a harness whose chat
  settings have `worktrees` and an IDE worker with `shell::worktree::create`.
- **New chat in this folder.** The menu of the folder row in a chat's side panel opens a new, unsent
  chat that works in the same folder, also when that is a worktree. It gets no worktree of its own.
- **A page can mark the caret in a chat's draft for text that comes later.** `host.chat.holdPlace()`
  keeps the place while the person types on, sends or opens another chat, and puts the text there in
  one undo step. Voice uses it for dictation. `host.chat.compose` is unchanged.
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
- **The rich text composer's `@` menu finds names with spaces:** `@Fix login` stays open
  as long as a found name contains it, and in ordinary prose Enter sends.
- **The rich text composer's `/` menu is today's** (Settings, Chat, "Rich text composer"): the same
  list, the same order, workers' commands, `/side` and `/model` included.
- **A menu row that is cut off shows in full** on a card beside the rich text composer's menus, for
  the row you are on. Not on a touch screen, where it would cover the others.
- **`$` and `:` for skills, in the rich text composer.** `$` lists your skills alone and puts in the
  one you pick, as `/skill:` does; prices such as `$5` open nothing. `:` puts the text of a skill
  into the message, for you to change before it goes out. Enter waits while it is read, and if you
  write on meanwhile your words stay as they are.
- **`#` finds pull requests in the rich text composer,** by number or by words of the title, and
  writes the address of the one you pick into the text. They are those of the folder's repository on
  GitHub, in a fork those of `upstream`. That needs the `github` worker; without it `#` lists files
  as before.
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
- **A chat whose agent goes on beside its question reads as working.** A card with
  `keep_working` no longer makes it say "waiting for your answer" while the agent works.
- **A question from the agent takes the composer's place.** It sits on top of the message box, so
  it can't scroll away. Pick an option (the number keys work with the focus in the question, on a
  Mac with Option while you type) and the next question follows; the last one sends. What you type
  in the box answers the question on screen instead. The X closes a question without an answer, and the row folds away. A message you
  were writing is set aside and comes back afterwards, with anything you typed as an answer and
  didn't send. While iii's own agent waits for an answer, no message goes out by itself: it would be
  taken for one. A question that arrives while you type waits until you pause or press send; if you
  type on after it came, the first Enter sends nothing and says why. What a
  page hands to the chat meanwhile (a picked element, a file) joins your message, not the answer.
  Files and pictures can go with an answer where the agent takes them. Questions from Claude Code
  and other agents show there too; a sub-agent's only once the agent above it has passed it on. The
  card in the chat stays as a record.
- **Arrange the chat rows yourself.** Settings › Appearance › Chat rows › Customize puts each item, such
  as the project, the time or the harness, on the line you want, or hides it, with sample chats that
  show the result. Kept per browser; "Compact" rows stay on one line.
- **A new chat says what waits for you.** Under the message box: chats that need an approval or an
  answer, runs and chats that failed, and answers not read yet; then where you left off, the
  project's changed files and chats written but not sent. Four rows at most, each opens with one
  click and can be put away, on every device. "See what iii can do" stays for somebody new.
- **A new chat says which pull requests wait for you.** With the `github` worker: one whose checks
  failed, one with changes asked for, a question to you, a review asked of you. One row for each
  reason, only of the chosen project and the one it was forked from. It opens the chat it is linked to, else its page.
- **A new chat suggests how iii can help,** from what you really do: a chat that stopped at a usage
  limit and can go on, or a schedule for what you asked by hand on three different days. One
  suggestion at most, last. The words you repeat are kept in this browser only.
- **A chat with something unsent in its composer says so in the list,** with a pen and a light
  yellow tint. The open chat isn't marked. The X on its row empties the composer, files too, with
  five seconds to undo.
- **A draft you wrote in another browser is there when you open its chat,** come back to the window,
  or type after a pause. Until now the composer stayed as it was when the page was loaded, and the
  next key saved that over the newer text.
- **A chat you wrote but never sent stays in the list.** It leads the list in yellow, with its first
  words, and survives a reload with its text, files and settings. New chat always gives a fresh one.
  The X on its row discards it, with five seconds to undo.
- **Undo in the chat list.** Pinning, unpinning and archiving a chat or a project can be taken back
  for five seconds, with Undo at the end of the list or Cmd+Z (Ctrl+Z).
- **Panels belong to their chat.** A browser or IDE panel opened from a chat is that chat's: switch
  chats and it leaves with it, switch back and the same panel is there, at its width. The browser
  page still lists every open browser tab. Two chats side by side each have their own. "Show in
  every chat" in the pane menu keeps a panel whichever chat is on screen. Panels already open stay
  in every chat. A worker page joins in with `belongsTo: 'chat'`; every other page stays shared.
  `tabs.follow_chat: false` in the `console` configuration switches it off.
- **What an agent opens is shown beside its own chat.** `ade::workspace::open` for the browser or
  the IDE, called from a chat, opens it as that chat's panel and leaves every other chat and the
  active tab alone, unless a tab already shares the page. New `conversation_id` input for agents in
  a shell (`$III_SESSION_ID`), `belongs_to` to override whose a page is, `chat_panels` in `list`.
  For such a panel the answer has no `tab_id` and no `column`.
- **Contrast, chat width and panel animation in Settings, Appearance.** Contrast follows the device
  (more where it asks for more) or is softer, standard or more; the chat's column is comfortable,
  wide or full; panels take 0 to 400 ms to open. Each counts for this device, like the theme, and
  has a reset. Nothing changes until something is chosen.
- **Share a reply from the phone.** A button under a reply hands its text to the system's share
  sheet, so it goes to any app without copying. It shows where the browser has one, which needs https.
- **⌘K finds settings.** Type "theme", "clock" or "shared folders" and the row of Settings › General
  is among the results; Enter opens Settings at that row. Only rows this engine shows are listed.
  The filter "Settings" shows them alone.
- **A project has an icon of its own**: the favicon, app icon or logo in its repository (the dark
  one in the dark theme, where there are two), else one or two letters from its name, in its colour.
  A logo in one dark or one light colour gets a ground in the theme in which it couldn't be seen.
  An SVG with colours for both themes follows the console's theme, not the computer's.
  It takes the coloured folder's place in the sidebar and its rows, the chat header, "Move to
  project", Settings and the dialogs that list projects. **Edit project** has an Icon row to choose another: a symbol
  or letters in the project's colour, an emoji, a picture, or "Only the colour" for the folder;
  "Automatic" takes the choice away. A picture (PNG, JPEG, WebP or SVG) is chosen with the button,
  dropped on the Picture tab or pasted while it is open, and scaled to at most 128 by 128 pixels in
  the browser. The row shows only with a harness that takes icons, and the repository's icon needs
  an `ide` with `shell::workspace::icon`.
- **A new project starts with the name and colour its repository suggests**, from the
  `iii.project.json` at the top of the first folder that has one, or its `t3.json`. What a person
  types or picks stays, and a name another project has isn't suggested. A project that is there
  already is never changed by the file. **Edit project** says in one line under the folders what in
  the file doesn't count and why. Needs an `ide` with `shell::workspace::project-file`.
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

- **The composer's harness picker no longer draws over the buttons beside it.** In a narrow chat
  pane the group of controls on the left shrank under its own buttons, and the harness picker
  and the model sat on top of them. That group now keeps the width of its buttons, the harness
  picker folds to its mark in a narrow row as the other pickers do, and the model's name is what
  gives way.
- **A message you just sent keeps its bubble.** It could lose its background until a reload if its
  movement was cut off right at the start.
- **Dismissing a question of Claude Code or another agent tells that agent.** The X in the notice
  above the message box closed the question silently, and the agent waited for an answer for ever.
  Where a question needs an answer, there is no X.
- **What you write while a new chat is still starting is saved.** Words typed right after the first
  message, and files attached then, were gone after a reload.
- **A sent message no longer comes back as a draft.** Sent while its draft was still being saved, or
  after a save whose answer got lost, a message stayed in the session as an unsent draft and was
  back in the composer after a reload.
- **A chat let go right after it was dragged stays where it was dropped.** Without a last move of the
  pointer it went back to its old place.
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
- **On an iPhone the text stays where it is when the finger lifts.** Rows that turned out higher or
  lower than expected while you scrolled were made up for all at once afterwards, and the chat jumped
  by up to a third of the screen.
- **The "latest" button has a solid fill.** In the dark theme the chat's words showed through it.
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
  finished one never shows them. Mermaid now draws in a document of its own, whose policy lets only
  its script and `data:` through; a diagram with a remote `img` shows its source instead.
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
- **A chat that finishes while you are elsewhere no longer misses its mark.** With another change on
  the way at the same moment the list overlooked it, and the chat looked as if its reply had been read.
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
