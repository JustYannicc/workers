# Changelog

## Unreleased

### Added

- **A pasted API key stays out of the message.** A key pasted into the draft, alone or as
  `NAME=value`, one per line, becomes a chip above it. "Keep out of the chat" puts only its name into
  the message. When the agent asks for that secret with `harness::ask::secret`, the card shows the
  command and has the key filled in; Save stays the person's. The key is only in the memory of that
  browser tab: a chip until you decide, a kept key for up to an hour. A reload forgets both, and the
  card then asks for it. "Paste as is" and ⌘⇧V / Ctrl+Shift+V put the key into the draft as before. For chats with iii's own agent,
  where the harness has `harness::ask::secret` and `secrets` has `secrets::once::set`.
- **Add a secret to a message on purpose.** `/secret` in the message box opens a dialog for a value of
  any kind and its name. It goes the way of a pasted key: only the name is in the message, and the
  card of `harness::ask::secret` has the value filled in.
- **One terminal for every page, on Ghostty's engine.** Worker pages can draw a terminal with
  `components.SharedTerminal` from `@iii-dev/console-ui` instead of bringing an xterm of their own.
  It runs libghostty as WebAssembly, follows the app's theme, and falls back to xterm in a browser
  where the engine can't start. A link in it opens on a click only, and only as http or https; a
  program in it can't read or write the clipboard. The engine loads with the first terminal that is
  shown. The IDE is the first page that uses it.
- **The effort beside the model as bars.** Settings, Appearance has "Effort display": the level's
  name, as before, or bars that rise from the model's lowest level and are filled up to the chosen
  one. The tooltip with a mouse and the button's name for screen readers still say the level.
  Default, Max and Ultra get no bar and keep their name, so Extra High fills all bars also where
  the model has Max above it. Off is all bars faint. A model with fewer than two levels that get a
  bar, or with more than seven levels, not counting those that always stay a word, keeps the names.
- **Doing what a pull request or an issue needs, on its page.** Comment, answer, review, approve,
  close, change title, text, labels and people, turn auto-merge on or off, and merge: with a second
  click that names the commit, the branch and the method. Only that commit goes in; when somebody has
  pushed, nothing is merged. A page shows what your account may do, and says why something is grey.
  When no answer comes back it says that it may have been done, looks, and never repeats it by
  itself. A comment, a review or an answer you
  began is kept on this device until it is sent.
- **Comments on the lines of a pull request, sent as one review.** Choose lines with the pointer or
  the keyboard; they wait until you send them. After a push they stay, say that they were written on
  an earlier commit, and go to the same lines again while those say the same. Answer and resolve
  conversations where they stand, and tick files as viewed, on the service as well.
- **The issues page reads Jira.** An issue looks as it was written there, and the filters you saved in
  Jira stand among your saved views. An issue that is moved to another project stays open under its
  new key, with what you had begun. A comment only the team may read is marked "Internal", in Jira
  and in GitLab, and no longer folded away.
- **The pull requests and issues pages hear of changes instead of asking.** A worker that watches its
  service says so, and the pages have no timer for it: a comment, a check or a merge shows by itself.
  Nobody looks while you are in another tab; coming back shows what you missed.
- **Pull requests and issues open beside the chat**, from a link in a reply and from the side panel,
  where a connected service has them. Cmd or Ctrl and a click opens the website; "Open pull requests
  and issues here" in Settings turns it off.
- **Files can start collapsed** in the Code tab of a pull request: "Default diff file state" in
  Settings, with the other diff settings.
- **`#123`, `@name` and a commit are links** in what people write on a pull request or an issue, as
  on GitHub's and GitLab's own pages.
- Newest or oldest comment first: what you choose on one pull request or issue holds for all.
- **The artifacts of a pull request** have a tab beside its code: who attached what, how many commits
  came since, and the text of a report. It is there where the service has some.
- **A default merge method** in Settings, under "Repositories": merge, squash, rebase, or the one you
  selected last on this device. A project can have its own, in its dialog; the row names the projects
  that differ. A method the repository doesn't allow is never offered.
- **The code of a pull request without its tests.** "Hide test files" in the Code tab leaves out
  tests, mocks and fixtures and says how many; one with an open conversation stays. The files come in
  the order of a review: source, then tests, then lock files and what else is generated.
- **Agent credits are removed when merging.** "Co-authored-by: Claude" and "Generated with …" no longer
  end up in merge and squash messages; people stay as co-authors. The page of a pull request shows the
  message before you merge. On by default, in Settings under "Repositories", or per project.
- **A text in the box, written for you.** Under each box of a pull request or an issue: Generate, then
  Shorter, Try again and Undo. The model you chose for writing gets what the page shows and your own
  words, and the row names it before you press. Nothing is sent by itself, and without the `writing`
  worker there is no row.

### Changed

- **The new message box shows only what still has to be decided.** One button, "Chat options", lists
  the chat's agent and memory with their values, and the folder and branch while the Context pane
  is closed, shows a side chat or doesn't have them. It leads into each and back, and is there only
  while it has something to list. A
  button of its own is left for the memory while a bank is set, and for the agent while a new chat
  has more than one to choose from or the chat runs another than the default. What can't be changed
  while the agent works is off there and says why. The palette opens it as "Chat options". On a
  phone the "+" sheet is this menu. This is for Settings › Chat › "Rich text composer" only.
- **What is read is the same on every device.** A reply read on the phone is read at the desk, and
  "Mark unread" in a chat's menu, or in the one for several, keeps a finished one for later. A chat
  on screen counts as read only while somebody looks at the page. It is kept with the session
  (`session::mark-read`, `session::mark-unread`); a session-manager without them: per browser, as
  before. A chat behind another tab of its pane is no longer taken for one on screen.
- **A chat's row shows its pull requests and issues.** A badge for the pull requests and one for the
  issues, with the number of the one that is linked or how many there are, in the colour of their
  state. One opens its page; several open their list. Resting on the row names the pull requests,
  and Customize in Settings moves or hides both badges. One-line rows show the issues only. An
  engine that keeps no links shows none.
- **A question from the agent takes the composer's place.** It sits on top of the message box, so it
  can't scroll away. Pick an option (the number keys work with the focus in the question, on a Mac
  with Option while you type) and the next question follows; the last one sends. What you type in
  the box answers the question on screen instead. The X closes a question without an answer, and the
  row folds away. A message you were writing is set aside and comes back afterwards, with anything
  you typed as an answer and didn't send. While iii's own agent waits for an answer, no message goes
  out by itself: it would be taken for one. A question that arrives while you type waits until you
  pause or press send. One that comes over a message you had begun leaves the caret out of its box
  until you click it or press Tab, so what you type on doesn't become the answer.
  What a page hands to the chat meanwhile (a picked element, a file) joins your message, not the
  answer. Files and pictures can go with an answer where the agent takes them. Questions from Claude
  Code and other agents show there too; a sub-agent's only once the agent above it has passed it on.
  The card in the chat stays as a record.
- Switching a conversation to a model the router no longer lists is refused while
  `context-manager` only remembers its limits, as it is for one it knows nothing about.
- **Diagrams draw much faster, in the ADE's own colours.** Mermaid sources are drawn with
  `pele` instead of `mermaid`: the text stays the same, the pictures look a little different. A
  theme switch recolours a diagram in place, without drawing it again or moving the page. A formula
  (`$$…$$`) in a sequence diagram now shows as its text, and a node's `img` is never drawn.
- **A break in the connection no longer reloads the console.** After a network change or a sleeping
  laptop the page stays, with what was written, the open dialog and the place in the chat, and
  reads again what it may have missed; workers' pages open anew after a break of a second or more.
  It reloads as before when the engine or the ADE was started anew, on a saved engine, and when
  something is unsaved, so the browser asks.
  A draft that another device sent meanwhile leaves the message box, and what was written on both
  is joined.
- **Another engine's worker pages load once you trust that engine.** Each saved engine or iii Cloud
  computer in Engines has a "Trust this engine" switch, off to begin with, also for the ones you
  already saved. Until it is on, the IDE, Kanban, the microphone and the settings forms workers
  bring stay out of that engine's tabs, and the console says so. Chats, traces, workers and the
  ADE's own settings work as before.
- **A key is no longer stored while the console can't read who may use it.** It wrote the key for the
  asking worker alone then, and the others lost it without a word. Now it writes nothing and says why.
- Enter that finishes a word in an input method (Japanese, Chinese, Korean) no longer runs the
  palette's first result.
- **A model's name in the picker has the row to itself.** Where two providers serve the same model,
  the provider stands under the name instead of beside it, where it cut the name off. A long name
  takes a second line.
- **The composer says what really holds for permissions.** A chat on Claude Code showed iii's
  "Manual", "Auto" or "Full", which have no effect there: Claude Code has a mode of its own. The
  composer now names that mode in its place, "Skips prompts" when Claude Code asks for nothing. A
  chat on iii with no approval worker connected showed nothing; it now says "No prompts", and a side
  chat of another agent's chat says "Same as its chat". A click leads to the setting that decides,
  the project's or the general one, or to the workers page, and the tooltip says which.
- **A text file of any kind can be attached.** `main.tf`, `schema.prisma`, `Makefile`: a file the
  console doesn't know by its name is recognised by its content. Before, the agent only got a
  sentence that the file couldn't be read.
- **A file you send right after attaching it is stored once.** A message sent before the file had
  arrived in the store sent it a second time. It now goes out with the copy that was on its way.
- **The `/` menu lists everything at once, best match first.** In a chat with Claude Code, Codex or
  another agent it has the agent's own commands and your skills; before, it had only the first. The
  exact name comes first, then names that start with what you typed, a word inside a name, a part of
  one, a close spelling, and descriptions last; accents don't matter, and what can't run now is at
  the end. Enter takes a command whose name has what you typed; a close spelling only once you move
  to it, so a path such as `/tmp` stays a path. Behind other words it offers what works there, your
  skills and `/model`. It opens with what it already knows, says when nothing
  matches or a list could not be loaded, and a list that lands late no longer moves the highlighted
  row. A skill in a draft from before a reload is attached again instead of going out as bare words.
  Each skill says where it comes from: this project, you, a worker or a kit (needs an
  iii-directory whose rows have `source`). `/Compact` works like `/compact`, and `/compact` with
  files attached keeps them and says why it did not run.
- **Personal details are covered until you point at them.** The email, username, organization and
  account ID of a sign-in, IP addresses, and the address of an engine on another machine show made-up
  text under a blur; the real text is not in the page. Point at one to read it; a click or a tap
  keeps it shown. Tooltips and the raw output of the engine's worker lists no longer name them, and
  the button that opens a Claude Code sign-in is no link any more, since a browser shows a link's
  address with the email in it.
- **Traces asks the engine for nothing while its pane is covered.** Behind another tab of its pane,
  or in a phone's hidden column, it went on reading the list, the strip and the open trace up to
  once a second. It keeps what it shows, and catches up once it is back if anything changed. The
  open trace is no longer read in a hidden browser tab either.
- **On a phone, Return starts a new line, and the send button sends.** With the default
  send key Return sent, so half-written messages went out. A keyboard attached to a phone or tablet
  still follows the send key chosen in Settings.
- **The copy button of your own message stands under the bubble.** It lay over the upper edge of
  the bubble, and on a message of one line it covered the last words. It still shows on hover.
- **Pictures reach the model where your sentence names them.** Each picture now goes right where its
  chip stands, and two files of one name are told apart: the second `image.png` is `image-2.png`.
  Before, the pictures went after the text in the order you added them: paste one, put another in
  front of it, and the model took each for the other.
- **Settings › Chat › Auto-compact: where Claude Code chats compact** while no size
  applies to all: at 400k, Claude Code's own size on models with a 1M window, or only
  at the model's limit. A size for all chats, a project or one chat now holds for
  Claude Code chats too.
- **The line you read stays where it is** when the pane changes its width, a picture above it
  arrives or older messages load. New text is followed again once you come back down to the end.
- **The chat is easier to read.** Text, headings, lists, tables and code have T3 Code's sizes and
  spaces, and what belongs together stands together. Text follows the size set in the browser.
- **Code wraps** instead of running out of the block, with a button per block to switch it off.
  The language and the buttons stay in view while a long block scrolls by.
- **A long message of yours folds** to its first lines, with "Show full message" to open it.
- A pin or an archived chat shows in every open chat list of the tab at once. Two lists side by side
  each kept their own, and the last one to change saved over the other.
- **A line map beside a chat.** One line for each message you sent: hover to read it and the reply to
  it, click to go there, arrows for the next and the one before. The lines in view are brighter.
- **Archiving the open chat opens the next one,** as snoozing it does, so going through finished
  chats is one click each. It goes on at once; when the engine refuses, the chat opens again, unless
  you have gone elsewhere by then. Undo brings the chat back to the list; one archived on another
  device leaves this one as before.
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
  a draft there, so that a click on its middle always opens the chat; on touch a card's draft is
  discarded from the menu too.
  Under a project's header the project is not repeated; sub-agents keep one line. "Rows" in the
  list's view options goes back to one line per chat ("Compact"): the status stands beside
  the title there, sign and word, as it does for an archived chat. A sub-agent's row has the sign alone. The words replace the dot glyph.
- **One set of logos.** A harness, the service behind it and its models show the same logo in the
  same colours in the composer, the chat, the sidebar, the pickers, Settings and setup. Codex was a
  blue cloud in one place and OpenAI's mark in another. The logos are T3 Code's, and the ACP
  registry's for other agents; they ship with the console, which never loads one from the internet.
  In the sidebar an agent the console doesn't know shows the logo it brings instead of a letter.
  In a reply's header the model's logo now stands beside the model's name. The console serves
  their notices at `/NOTICE.txt`.
- **The model's name stays readable in a narrow composer.** In the message box itself the harness
  is only its logo (its name is in the tooltip), and the decision model and memory are icons. The
  permissions, the agent and the effort fold earlier than before, one after the other.
- **Pages show their data sooner with many workers installed.** The console read every function the
  engine has several times while a page opened, 3 MB each time with 7,000 functions, and the page's
  own data waited behind it. It now asks for the few functions it needs. The whole list is read
  when somebody opens the `@` menu or the palette, and once for the Traces pane, after the page has
  loaded.
- **A row in the chat says what happened in the worker's words, and links to the thing.** A
  renderer's `rowSummary` title now leads over the agent's description, which moves to the line under
  it, and may name a chat, a file, a worker's page or a web address to click (`link`). A failed call
  whose summary has no line of its own keeps its reason. `@iii-dev/console-ui/row-words` gives a
  worker the state of a call (declined and stopped included) and the sentence for it.
- **A mentioned chat shows its title as it is now.** Rename a chat and every `@session` pill and
  its preview card say the new name at once, in every open tab; delete it and the pill stops being
  a link. Before, a pill kept the title it had read until it was drawn again. A title that is
  cleared goes away too, also in the chat list, where the old one stayed until a reload. After
  a break in the connection the names on screen are read again, as a rename may have been missed.
- **A chat whose worktree was cleaned up gets it back.** Its next message makes the worktree again, in
  the same place and on its branch, and so does "Bring it back" in the notice above the composer.
  This needs an `ide` worker with `shell::worktree::restore`.
- **A phone's keyboard leaves names, commands and addresses as typed.** The one-line field
  the console and the worker pages share no longer starts with a capital or gets corrected: `npx`
  became `Npx`, and the command failed. Answers, notes and other sentences keep both.
- **A new workspace opens with the chat alone.** Traces no longer opens beside it; it is still
  in the pane menus and the command palette. A saved layout stays as it is. A
  console whose layout was never changed has none saved, so it opens with the chat alone too.
- **A kit's example prompt can name any effort level.** The wizard sets it where the chosen model
  lists it. Before, a prompt could name only six, so not `max`. The level in the settings of the
  Telegram bot and of the Codex worker is a text field now, for the same reason.
- **Folder and branch leave the composer once a chat has started.** The row above the message box is
  there while you choose them, and goes with your first message. It comes back when that message
  was refused, and when the folder can't be reached. A chat keeps the folder it was
  started in; one that was started without gets a folder once, in the Context pane. The pane says
  which it is, under Project, and has the branch; "Change branch" in the palette leads there.
- **"Needs you" in the chat list,** in indigo and with T3 Code's icon, for a chat that waits for
  something only you can do ("Wake the Mac"). It stands apart from "Working" and "Waiting", and an
  approval or a question comes first. A sub-agent's shows on its main chat too. Needs a harness with
  `harness::waiting::needs-person`.
- **A picture is sent as what it is.** The console reads an attached picture's type from its
  bytes, not from its name, and opens it before sending. A WebP saved as `.png` goes out as WebP.
  A damaged file, or one that is no picture, is left out with a notice. Before, the provider
  refused it, and every later message in that chat too.
- **The browser's tab says which chat is open.** Its name stands first, then "iii ADE", so tabs and
  the list of windows can be told apart. Without a chat on screen, or before it has a
  name, it is "iii ADE" as before.
- **On an Android phone, Back closes what is open.** The topmost picture, dialog, sheet, menu or
  sidebar drawer goes first, and the page stays; Back left the page before. Settings keeps its own
  steps back. The traces page's menus and dialogs don't do it yet.
- **A long output is fetched when its row is opened.** A chat page brings a brief of it: enough for the
  closed row's exit code or count. A result that arrives while the chat is open comes as a brief, too.
  Opening a group no longer fetches every output in it. For reading, searching and listing files so far; a
  renderer agrees for its functions with `rowFromBrief`. Failed and running calls
  and pictures shown in the chat come whole as before, and so does everything from an older
  `session-manager`.
- **Chat names come from the harness.** The console no longer asks the chat's own model for a
  heading. It shows the first words, marked as provisional (`title_by: "client"`), until the
  harness names the chat with a small model. With an older harness a new chat is named after its
  first turn.
- **"Scroll to end" in a chat you've scrolled up.** The button that said "latest" is a small round
  pill now, and the command palette calls it the same. Pressing it no longer takes the caret out of
  the message box, so a phone's keyboard stays open.
- **What the agent did reads as quiet lines.** One call is one line without a card around it; several
  are a line that opens to their list. A long list stays about ten lines high and scrolls by itself.
  What waits for your approval keeps its card, so it stands out.
- **A reply shows the reply.** The agent and model head a reply only where either changes, no longer
  a first one the composer already speaks for, and by name ("Codex", "GPT-6.0 Astra") instead of by id. Under a reply are copy and the time, on hover or keyboard focus and always on a
  touch screen. How long the turn worked moved to its first batch of calls ("Worked for 39s").
  Gone: the side chat button (select text, or New under Sidechats in the context pane), "Download
  as Markdown", the ⋯ menu, the changed-file chips (the calls and the context pane's Changes name
  the files) and the words "beginning of conversation".
- **The window where an agent signs in draws on the shared terminal.** Links still show their whole
  address before they open, F6 still leaves the terminal, and of several windows on one sign-in
  only the one that has it answers the program. If no terminal can be drawn, the window says so. A
  smaller window that only watches now wraps long lines instead of scrolling. In a program that
  uses the mouse, a link opens with Ctrl or ⌘ and a click, and a swipe sends arrow keys.
- The `/ws` proxy adds the same token to `secrets::once::set`, which saves a value one worker may
  read once.
- **A whole path with a line opens from running text.** Reviews and compilers write
  `/repo/src/greet.ts:12-15` without backticks. A chat now shows it as `greet.ts:12-15`, with the
  whole path on hover, and a click opens the file at that line.
- **A stray click beside a dialog no longer throws away what you typed.** Once a text field in it
  was changed, a click beside the dialog and Escape leave it open, in the console and on every
  worker's page; the X and Cancel close it as before. Take the text back, and the click closes it
  again. Search fields don't count, and a dialog that asks by itself still does.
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
- **The chat list starts with one row:** Search, the view options and New chat. The first chat
  stands right below it, where three rows and a heading were. "New project" (or "Add folder") and
  "Import chats" are the last rows of the view options.
- **After a break the chat list asks only which chats changed.** It reads those, and the open chat
  only if it is one of them, instead of the whole list and every open chat. The clean-up of answered
  side chats still lists everything. It needs a session-manager with `session::changes`; with an
  older one the list is read as before.
- **A chat whose folder is gone stays where it is.** Opening it, or sending in it, used to move it to
  the default folder, and the next message then worked there. Now nothing is sent, the text stays in
  the composer, and a notice above it offers "Check again", "Choose folder" and "Go on without a
  project". A folder that is back is noticed at the next message. A new chat still starts in the
  default folder when the one it was given is gone, and now says so. Messages that were already
  queued are the harness's and still run.
- **A call the turn left without a result no longer wears a green tick.** It says "No result: the
  turn ended first". One that ended while the chat was closed or offline is known to be over and
  loads its result when opened. A refusal by a rule or the chat's policy reads as declined.
- **Broadcast mode, for a stream or a shared screen.** It paints over the emails, phone numbers, IP addresses, keys,
  passwords and amounts of money it finds in chats, code, tool output and worker pages, and over your
  own words, and blanks pictures, terminals and embedded pages. Pointing at a detail doesn't show it.
  Turn it on in Settings › General › Privacy, from the command palette or with `⌃⌘H` (`Alt+Shift+H`);
  a badge shows that it is on. Copied and sent text stays as it is. It looks for
  patterns, so it misses some.
- **A chat's header shows a sign only when it says something.** An empty chat has no context meter;
  it appears with the first message. The status dot shows while the chat works and after a turn
  failed; an idle chat has none. Screen readers still hear every change.
- **An iPhone photo that can't be read says so before you send.** Only Safari can convert HEIC. In
  other browsers the composer now tells you when you attach one, not after the agent answered
  without it.
- **What you attached stays in your sentence.** In a sent message a picture's or file's chip stands
  where you put it, by its name. One tap on a picture's opens it. Before, all chips moved to a row
  above the words. The same after a reload and in a fork.
- **Archive in the chat list archives the chat, on every device.** It only filed the chat in that
  browser. Archive, Unarchive and Undo now go through `session::archive` and `session::unarchive`, and
  the Archived section shows what any device archived, the last one first. A chat that works, or whose
  sub-agent does, can't be archived; one that waits for you asks first, and the folded section says
  when a chat in it waits. Writing in an archived chat brings it back. What a browser had filed by
  itself stays there: a line in the section counts it and offers to archive it everywhere. Archived
  projects are still per browser. A session-manager without the two functions: as before.
- **Attached pictures keep more detail.** A large picture is shrunk to 2576 px on its long edge,
  what Claude 4.7 and later read, instead of 1568 px. A PNG stays a PNG, so the small text of a
  screenshot isn't smeared, and a picture that has to become a JPEG gets a white background where it
  was transparent, not a black one.
- **The palette's search finds chats, not their sub-agents.** They repeat their chat's words, and
  many of them pushed the chat itself out of the list. They open from their chat, as before.
- The divider between two panels is easier to grab: 12 px instead of 6, and it looks the same.
- **The palette's search finds archived chats.** The best ten stand below the other chats and say
  "Archived". One opens in a panel of its own and stays in the archive.
- **An ACP agent's requests follow the permission mode in the composer.** With an acp-client
  that follows it, Manual, Auto and Full count for the requests Codex and the other ACP agents send, and set Codex's
  own mode too. The agent's mode menu says whether the permission mode sets it. Where
  something else decides, acp-client's settings or a mode picked in the agent's list, the composer
  shows that ("Allows all", "Allows edits" or "Shows requests") in place of a permission mode that
  would not count. The acp-client form has the choice "Follow the chat's
  permission mode", its default. In a narrow composer the permission mode keeps its word; it folded
  to a shield before. An older acp-client with no `auto_allow` set still allows every
  request, though the form then shows the new default: update acp-client with the ADE.
- **A permission mode this console may not change says so.** When approval-gate refuses a change,
  a notice above the composer gives its reason and the picker shows the mode that holds; it went
  back without a word. When the gate's `deciders` don't name the console, the mode is shown with a
  lock and the reason, and no choice is offered. An older gate doesn't say so beforehand.
- **"Manage models" is gone.** What is left of it is **Providers**: who serves iii's models, their
  settings. It opens from Settings and ⌘K; the picker's + adds one (below). A model you never use can be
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
- **The Console proves it changes secrets for the person.** The `/ws` proxy adds the `secrets`
  worker's manager token to the page's `secrets::set`, `access`, `import` and `delete` calls. A
  `secrets` worker from before the token gets the calls unchanged. Update the ADE before
  `secrets`: with an older ADE, a newer `secrets` refuses to store a key from the Console.
- **The permissions are in sight on a phone too.** They stood only inside the "+" sheet. An icon
  beside the "+" now shows the mode, and a tap opens the choice. Each mode has an icon of its own,
  also where a narrow composer on a desktop shows nothing else: a shield for Manual, one
  with a check for Auto, a crossed-out one for Full.
- **"Hide whitespace" means what it means in git.** Spaces, tabs and line ends don't count wherever
  they stand in a line, so `foo(a,b)` and `foo(a, b)` are the same; a hard space still counts.
  It only looked past the start and the end of a line before.
- **A new chat asks what to build in the project.** "What should we build in shop?" replaces the
  logo, the headline and the line under it. The project's name opens the project picker, on a phone
  too, and "or start without a project" stands under it. The composer starts a little over the
  middle and keeps its place whatever appears under it.
- **Tables, documents, slides, notebooks and e-books named in a reply open with a click.** A name
  in backticks such as `data/orders.csv` or `plan.docx` had no mark and stayed plain code. An
  ending alone, as in "export it as `.csv`", is no longer taken for a file.
- A new file in the chat has the same colours as every other diff.
- **The model's button says the level by its name.** "Default (Medium)" is "Medium" there. Where
  the model doesn't say which level is its default, the button says nothing; the picker still says
  "Default". Who serves the model and how it is paid for has no button of its own beside it any
  more: it is the picker's last line.
- **A long reply costs less while it is written.** Blocks that are finished keep what was drawn; only
  the last one is read again as text arrives.
- A double click on inline code in a reply marks all of it, a command or a branch, not one word of it.
- **What goes wrong around the model is one quiet line, not a card per failure.** A provider that
  doesn't answer, a usage limit and iii's own tries stand as one line among the calls: what it was,
  how often and since when. A click shows each one in the provider's words. Once an answer gets
  through, the line stays small. The card shows only while you have to do something, such as sign in.
- **Chats have no description any more.** Conversation details no longer edits one, its recent ones
  or "Let the agent keep it up to date", and the command palette shows and searches a chat's name
  only. Names work as before, and a chat that has a description keeps it in the store, unread.
  "Session descriptions" stays in Settings only on a harness that still writes them, to turn that
  off.
- **Functions and Observers draw less, and their ages keep counting.** A call on the bus draws the row
  it belongs to, not the whole list, and "12s ago" or "in 4 min" moves on by itself.
- **The console draws less.** It is built with the React Compiler, so most parts draw again only when
  something they show has changed.
- **On a phone, pulling the conversation down puts the keyboard away.** It covered half of what one
  wanted to read back. The draft stays.
- **The way to an answer is one line.** Once a turn is over, its thoughts, calls and words in
  between stand behind "Worked for 9s" above the answer; a click shows them. What needs you stays in
  sight: an approval, a question, a failed call, a card such as a sub-agent's or a picture, and a
  turn that failed. A turn you were reading, or opened a call in, stays open. Work you wrote into the
  middle of folds with the next answer, as "Worked for 12m so far", and its last words stay.
- **A chat opens where you left it.** Also after a reload, and in older messages that aren't loaded
  yet. A chat left at its end opens at its end. The place is kept in this browser tab only.
- **One question to several models.** In a new chat, Shift-click models in the picker, or press
  Shift+Enter on them. Sending starts a chat for each, in a git worktree of its own from the same
  commit, and the box is free for the next question. Without a git repository none starts and the
  message stays. If one is refused, the others go on, and that one keeps the message as its draft.
- Opening the console no longer installs `voice` in the background. Click the
  microphone in the composer to install it and start dictation.
- **Chats at work cost less.** The dots before a chat's name that show what it is doing only fade
  now. They changed their colour too, which kept the browser at work on every dot in every frame.

### Added

- **A new message box to try: Settings › Chat › "Rich text composer".** It shows headings, lists,
  bold and code as you write, instead of their Markdown. It's off by default and set per browser. Both
  boxes keep the same draft, so an unsent message and its files stay when you switch. If it can't be
  loaded, the usual one takes over and says so. A build starts everybody on it with
  `VITE_ADE_COMPOSER=rich`; a choice made in Settings wins.
- **A marked part of a chat is copied as Markdown.** Links keep their address, lists their numbers,
  code its fence, and tables, mentions and pictures what they mean; a mail or a document gets clean
  HTML. Words marked inside one line stay just those words, and lines inside one code block just those
  lines. Across several messages the names, times and buttons stay out. The bar over marked text
  copies the same.
- **Open in VS Code, Cursor or Zed, always in reach.** The chat header has a button that opens the
  chat's folder in your preferred editor, the one you picked last. Its menu and the
  context pane's folder menu list all three; the palette has the preferred one. The key is ⌃⌘O on a
  Mac and Alt+Shift+O elsewhere. In VS Code and Cursor a folder opens in a window of its own instead
  of replacing the last one; Zed follows its own setting.
- **A picture opened from a chat goes into the message with one click.** "Add to message" in the
  viewer attaches it to the message of that chat, for you to send.
- **Writing in Settings.** The page the `writing` worker brings has its name and icon in the list:
  one place for the model, your style and your rules for titles and other short texts.
- **An audio file says how it reached the model.** Its chip reads "Sent as a recording", "Sent as a
  transcript" or "Not transcribed".
- **Before an update, a restart or a stop, the Workers page says what it would interrupt.** The
  question names the chats at work and what happens to each: it stops working and doesn't go on by itself,
  it loses the call it is making, or it pauses and goes on. It counts the background commands and
  open terminals that end, and says when it couldn't check. Restarting one worker, or saving its
  settings, asks only when something would be lost, or when it couldn't check.
- **The rich text composer's `/` menu is today's** (Settings, Chat, "Rich text composer"): the same
  list, the same order, workers' commands, `/side` and `/model` included.
- **Why a check failed, beside the pull request.** "Log" opens the end of what it printed, with its
  errors in red, and "Run again" runs this check alone, after a click that names it. The checks are
  unfolded when one needs somebody. Where a service offers neither, the link stays.
- **`/clear` starts a fresh session in the same chat.** After it a line above the composer says that
  your next message starts one; its X keeps the current session. Then "New session" stands in the
  chat: everything above it stays on screen, and the agent sees none of it. During a reply `/clear`
  waits in the queue as a row of its own, in front of that message. Files and skills you attach go
  with the message, and a handover to a new chat tells only what is below the line.
  It needs a harness worker with `capabilities.clear`; with an older one the menu says so, and a
  typed `/clear` is never passed on to the agent.
- **Adding an engine leaves you where you are.** "Add" checks it and keeps it in the list, "Add and
  open" goes there. An address pasted with its token fills both fields, and one you have already is
  offered to open. Before a tab moves to an engine that isn't at this machine's own address for the
  first time you are asked, with the whole address, and again when that changes. An engine saved
  earlier is asked about the next time you switch to it.
- **A pull request's row shows its branch**, and its repository unless only one is chosen. In a
  search, one with a word in the title and another in its branch or author comes before what was only
  found in the text.
- **Pinned chats are the same on every device.** The engine keeps the pins and their order
  (`session::pin`), so a chat pinned on the phone is on top on the desktop too. Pins made in a
  browser before go there when it opens the console, in their order. An archived chat keeps its pin
  and is back in its place once it is unarchived. With a session-manager without `session::pin`
  they stay in the browser, as before.
- **Search says why it found a chat by its pull request or branch.** With no message to show, the
  palette names it under the title: `acme/shop#12` or `feat/login-fix`. Needs the session-manager
  that finds chats by them.
- **⌘K finds projects.** Type a project's name or folder; Enter starts a chat in it, in the folder
  used last there. The filter "Projects" shows them alone.
- **A chat at its usage limit says so at its end, with what you can do.** "Usage limit reached. Carries
  on at 23:00" with "Don't wait" and "Try now", or "Back at 23:00" with "Carry on at 23:00" where it
  doesn't go on by itself. The card of the failure asks for nothing while the chat waits, once the
  limit is back, or after the chat has tried again. For a Claude Code account the card above the
  composer keeps to the other accounts, and the time stands in one place. "Carry on after a usage
  limit" in Settings › Chat turns waiting on or off; it is off at first. Needs a harness with
  `harness::usage-limits::list`.
- **A panel can fill the workspace and go back.** Alt+Shift+E (⌃⌘E on a Mac), "Expand panel" in the
  pane menu or the palette. The others stay open behind it, at their widths; the same key, "Show
  all panels" above it, or going to one of them brings them back.
- **A reload no longer loses what you were sending or changing.** A message whose files still
  upload comes back into the message box, files and all, when the page goes away before it
  was sent. One that did arrive is not offered again, and when nobody can tell, the chat says
  so. The unsaved words of an edit in the queue open again at their message.
- **Send and go to the next chat.** Cmd+Enter (Ctrl+Enter elsewhere) in a chat that has started sends
  the message and opens the chat below it in the list; after the last one a new chat opens. With
  Cmd+Enter as the send key it is Cmd+Shift+Enter. Until now Cmd+Enter only sent. It still only
  sends, and stays, while the chat works, has queued messages or sub-agents at work, or waits on an
  observer, and with a message you began during a turn.
- **Your editor opens files on another machine over SSH.** Set the SSH host under "Editor
  settings…" in the same menu. When the engine's address is another machine, the first open asks
  for it. VS Code and Cursor need their Remote SSH extension.
- **⌘K finds settings.** Type "theme", "clock" or "shared folders" and the row of Settings › General
  is among the results; Enter opens Settings at that row. Only rows this engine shows are listed.
  The filter "Settings" shows them alone.
- **A button for a page in the chat's header.** A worker page that belongs to a chat can ask for
  one with `chatButton` in `host.pages.register`: it opens the page beside the chat, closes it
  again, and its shortcut works anywhere in the chat. The IDE worker's terminal is the first.
- **The rich text composer's `@` menu finds names with spaces** too, as today's does: `@Fix login`
  stays open as long as a found name contains it, and in ordinary prose Enter sends.
- **You see which chat stopped a run.** "Stopped by Fix login bug", with the name to click, in
  place of the general notice.
- **A chat in its own browser window.** "Open in its own window" is in a chat row's menu, the chat's
  header menu and the command palette. Meanwhile the main window shows "This chat is in its own
  window" with **Bring back here** and **Show window**. What was typed and attached but not sent
  goes along in both directions, and a message still on its way out is waited for. A draft written in
  one window of the browser shows in the others that have the same chat open. Links to other
  chats, a new chat and pages open in the main window, or in this one when there is no main window.
  It opens at 1080 × 800 or the last size used. Not offered on a phone.
- **Ask an agent for a look.** "Make iii look like a forest": the agent makes a theme and it shows in
  the browsers that have that chat open, with Undo and Keep. Undo is back at what you had, also after
  several changes and a reload. An agent sets colours and nothing else, through the same checks as a theme
  from a file, never changes a theme of yours, and at most four times a minute
  (`ade::themes::list`, `ade::themes::set`).
- **Undo in the chat list.** Pinning, unpinning and archiving a chat or a project can be taken back
  for five seconds, with Undo at the end of the list or Cmd+Z (Ctrl+Z).
- **A diff says what it leaves out.** Hidden whitespace, with a button to show it; that only the line
  ends changed. A screen reader hears "Added" and "Removed" with each changed line.
- **A worker can put an entry into the bar over marked text.** `host.chat.registerSelectionAction`
  adds an icon after "Copy" and "Ask in side chat" when the mark lies inside one finished reply,
  and gets the reply, its text and the marked range, such as for reading it aloud from there.
- **One set of diff settings, for every diff.** Settings has a "Diffs" section: stacked or side by
  side, red and green or blue and orange, and whether changes in spaces, tabs and line ends are
  hidden. The chat, the IDE, the Workers page and worker pages follow it at once. It is kept on
  this device, like the theme. A diff in a narrow place is stacked either way, and so is a new or a
  deleted file.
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
- **A new chat suggests how iii can help,** from what you really do: a chat that stopped at a usage
  limit and can go on, or a schedule for what you asked by hand on three different days. One
  suggestion at most, last. The words you repeat are kept in this browser only.
- **A repository on GitHub can be cloned with the account that is signed in in the `github` worker**,
  also a private one. "Use your GitHub account" on the page where the folder is chosen is on until
  somebody turns it off, and this browser remembers it. When the account can't be used, the page says
  so before there is a project. Later fetches use this computer's Git sign-in. Needs an `ide` with
  `shell::repository::clone-with-account`.
- **Name a folder outside the project in a message.** `#~/` or `#/` lists the folders there, like the
  folder picker does, and goes on with the path you type; `@` does too. The agent gets the path and
  reads the folder itself, with the permissions it has. Nothing is uploaded.
- **Look at a related chat without opening it.** Hover or keyboard focus shows its title, model,
  effort and speed, its state, its branch or folder if it is another one, and the last thing it
  said, read only then. "Details" in the row's menu shows the same on a touch screen.
- **Settings › Harnesses knows an agent whose key iii keeps.** Before a sign-out it says that iii
  deletes the key, not that it signs out outside iii too. After it, the row says where the key stays
  valid, with the link. A key that its maker refused shows why, beside Sign in.
- **Which build runs, at a glance.** A debug build of the ADE, a page from its development server,
  or a pre-release of the ADE or its engine says so at the top left: "Dev", "Alpha", "Beta", "RC", or
  "Preview" for any other kind, with the corner in that build's colours and the tab's icon to match.
  Hovering it names the versions that are known. A stable release looks as before. `GET /runtime`
  carries the ADE's `version`, with `+dev` behind it for a debug build; the
  engine's comes from `engine::health::check`. The artwork is T3 Code's.
- **What to know before the first message to an agent.** An agent can say something a person
  should know first, such as whose account pays for it. The model picker shows it under that
  agent's models, and a new chat above its composer. One that can't ask before a step runs on
  Full only: in a chat on Manual or Auto the chat says so, with what Full means and a button to
  enable it for that chat. Nothing switches by itself.
- **Links to `localhost` open in iii's browser.** In a chat they mean the machine iii runs on, not
  the one you read the chat on. Every other link opens in your own browser as before;
  **Settings → Chat → Open links in** turns that round. With Cmd, Ctrl, Shift, Alt or the middle
  button a link always opens in your own, and the right mouse button offers both. It needs the
  `browser` worker with a page that belongs to its chat.
- The card that names a chat's folder no longer lies in the way of the row's menu and pin.
- **A chat that waits for a secret says so.** The harness's private card for a key or a password
  (`harness::ask::secret`) counts as a question: the chat reads "waiting for your answer", the
  notice above the composer names it and jumps to it, and the card stays open while you scroll, with
  what you typed in it. Once its time is up it no longer counts.
- **Select all, then copy, takes the whole chat.** Every loaded message lands on the clipboard, not
  only those near the view, and nothing of the console around the chat. If older messages aren't
  loaded, the first line says so.
- **The send button goes on where a chat stopped.** After Stop, an error or the step limit, and
  with nothing written, it shows a play sign: one click and the agent goes on, in every harness,
  and paused messages follow. Write something and it is Send again. It stays away while a question
  or an approval waits, and until a usage limit has ended. Needs a harness with `harness::resume`.
- **Line breaks, raised numbers and parts that fold in a reply.** A reply that uses `<br>` in a
  table, `<sup>`, `<sub>`, `<kbd>`, `<mark>`, `<b>`, `<i>`, `<u>`, `<code>` or `<details>` shows
  them drawn; until now the tags stood there as text. Only these, never with an attribute: every
  other tag stays text.
- **Agents of the public ACP registry, in Settings.** With an acp-client that installs them,
  Settings has "Agents from the registry": search the list, see what an agent would bring and from
  where, install exactly that, then say when chats may use it. An update goes through the same page
  and never comes by itself; one click goes back to the version before, another installs the same
  version again when its files are damaged, and Remove takes iii's copy away. The search is T3 Code's.
- **Settings say what your hooks do in each harness.** A harness that is ready has a line on
  whether a hook set in iii can refuse its calls (one whose `harnesses` name it), can only add to
  what it reads, or doesn't reach it. An engine that doesn't tell shows no line.
- **You see which schedule, workflow or worker sent a message.** A prompt a schedule sends into a
  chat stood there as if you had typed it. It is folded to one line now, under the schedule's name,
  as another chat's message is. A sender this console doesn't know changes nothing. The schedule's
  name opens it on the schedules page.
- **Menu opacity in Settings, Appearance.** Menus and popovers can let the page shine through, from solid,
  which stays the default, down to 40 %. The settings say from where on quiet text can be hard to read.
  Dialogs, approvals, the composer and a menu that takes a key stay solid; so do all with more contrast, or when the device asks
  for less transparency.
- **A draft you wrote in another browser is there when you open its chat,** come back to the window,
  or type after a pause. Until now the composer stayed as it was when the page was loaded, and the
  next key saved that over the newer text.
- **A new project starts with the name and colour its repository suggests**, from the
  `iii.project.json` at the top of the first folder that has one, or its `t3.json`. What a person
  types or picks stays, and a name another project has isn't suggested. A project that is there
  already is never changed by the file. **Edit project** says in one line under the folders what in
  the file doesn't count and why. Needs an `ide` with `shell::workspace::project-file`.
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
- **`InertMarkdown` for worker pages.** Markdown from a file nobody vouches
  for, such as a notebook that opens as its preview, without anything
  happening by itself: mentions and file or storage references stay text,
  only the pictures in the text or handed over with it are drawn, and links
  lead to the web or a mail address on a click. `Markdown` stays as it is.
- **Workers bring commands of their own.** A function with a `command` in its metadata is in the
  `/` menu while its worker runs, with the worker's name beside it. It gets what you write after
  the command and answers with words for the composer, which you send yourself, or a line in the
  chat. When iii, the chat's agent or another worker has the same name, it is written
  `/worker:name`. How to add one: the skill `ade/commands`.
- **Queued messages stand at the end of the chat.** Each looks like the message it will be, dashed
  until it is sent, and can be read in full; before they were one-line rows above the message box.
  Of a longer queue the first two show, and "Show all" the rest. Drag one by its grip or move it with
  the arrows beside it. Mod+Shift+Enter sends the first one now, Alt+↑ with the caret at the start
  opens the latest for editing,
  and both are in the shortcut list. Scrolled up, the way back to the latest message says how many
  wait.
- **The click that installs Voice again starts the dictation** also in a browser that remembers
  dictation as switched off: it waits for a microphone that can start.
- **Agents know which device you write on.** Each message says whether it comes from a
  computer, a phone or a tablet, its system and the browser, so "the downloads folder here"
  means the one in front of you. Settings › General › Chat names this device, and
  turns it off for new messages from all your devices. Point at a message to see where it was written.
- **Share into iii from an Android phone.** The installed console is in the system's share sheet: a
  picture, a link, text or files wait above the message box, where you add them to a message or
  discard them. Nothing is sent by itself. A share is kept for a day after you added it, in case the
  message is lost. It needs https; iPhones offer this to native apps only.
- **Chat actions from the title.** Its existing menu also snoozes and settles the chat, and uses
  the engine archive with the same waiting-chat question and Undo as the list.
- **Settle a group of chats.** Choose "Settle group" in its menu. Chats still at work settle when
  they finish. Pinned chats, chats with drafts and chats that need you stay open, and the list says
  how many and why. One Undo takes back the change. "Reopen group" brings back the settled chats
  even if others stayed open. When the whole group is settled, find its menu under Settled.
  A group's colour now shows lightly behind its heading and chats.
- **A chat's row says how the checks stand.** Behind the badge of its pull requests stands a dot and,
  where there is room, a count: `9/22` while nine of 22 run, `2/22` when two failed. The lists behind
  the badges, the Context panel and links in a reply show it too, for every service whose worker says
  it. The list reads linked-item standings from the harness in batches while it is shown; it never
  queries GitHub directly. Older checks say "last known", and an old running check has a grey dot.
- **A Working section.** It gathers the chats at work in a folded section below the others,
  the one you wrote to last on top. A chat comes back
  two seconds after its turn, so the list stays still between two turns, and at once when it needs you
  or failed. Pinned and snoozed chats stay where they are, and a chat that only waits for an observer
  is not at work. "Working section" in the list's view options turns it off; needs a harness with
  the Needs-you index.
- **A new chat asks which project it is for.** With several projects, New chat opens a list with the
  one used last on top: Enter takes it and the cursor is in the composer. Letters search projects,
  folders and their paths, Escape takes the marked one, and what is pasted goes into the message.
  A new chat you already gave a project keeps it: that one is marked, and Escape changes nothing.
  "No project" is always in the list and no longer decides the chats after it. With one project or
  none nothing is asked, nor from the "+" on a project. Without a project the page offers "Add
  project" and "Start without one". Settings › Workspace › "Ask which project" turns it off for
  every browser. New chat in the command palette now opens what the New chat button does. The quick
  dialog keeps what you wrote when New chat is pressed again or the list of models changes.
  The list is a page of the command palette, "New chat in…": Backspace on the empty field, or the
  arrow, goes back to the whole palette. The first nine places have a number (Ctrl+1 to 9 on a Mac,
  Alt+1 to 9 elsewhere). "Add project" is its last row and leads back to the list.
- **`/side` and `/model`.** `/side why is it red?` opens a new side chat, asks there and shows it,
  while this chat goes on, also in the middle of a reply; files go along, and `/btw` does the same.
  `/model` opens the model picker, also behind other words, and leaves the draft alone. Where one
  can't run, the menu shows it greyed with the reason; typed anyway, it says the reason and your
  words stay in the composer. So far only a chat that iii runs itself can have side chats; an agent
  that has a `/side` or `/btw` of its own keeps it. `/model` takes the place of an agent's own, such
  as Claude Code's, which the console doesn't follow; an agent that chooses its model itself keeps its
  own.
- **A theme editor.** Make a theme starts from the one you use: two colours are enough, the others can
  be set, too. The page shows it while you work, with undo, and is as before if you leave without saving.
  Pointing at a theme shows it, too.
- **The private card a person opened has its row in the chat** (`secret_card`), and
  a worker's call renderer can put something under a call's row, folded or open
  (`metadata.display: 'beside'`).
- **Say it, and the skill comes along** (rich text composer). "babysit this PR" lights up when you
  gave a skill the phrase `babysit`, and the message takes the skill with it, as if you had picked
  it from the `/` menu. The words show the skill when you point at them or tap them; Escape in them
  takes it back. A phrase out of a skill's own file is only offered, with a dotted line, until you
  press Tab or choose "Use it" in its card. Dictated words light up too ("baby sit this PR"), but not
  a phrase that only the clean-up wrote. Pasted text, quotes and code never light up, nor do the
  words of a command that no agent of the chat gets (`/side`, `/compact`, a worker's); those of
  `/goal` and of the agent's own commands do. Settings › Chat has the switch. Needs an
  iii-directory that answers `phrases`.
  **Skills by meaning**, a second switch there, is off by default: "tell me when CI is done" gets
  the same dotted offer without any phrase. For that the sentences you write, each with the
  names and descriptions of your skills, go to your judge's provider while you write, before you
  send, so it needs the `judge` worker.
- **A page can mark the caret in a chat's draft for text that comes later.** `host.chat.holdPlace()`
  keeps the place while the person types on, sends or opens another chat, and puts the text there in
  one undo step. Voice uses it for dictation. `host.chat.compose` is unchanged.
- **Whose panel is it?** With two chats side by side, a panel that belongs to one of them has that
  chat's name above it. A sub-agent's shown beside its chat has both: its chat's and its own.
- **Settings › Engines.** A page for every engine this browser knows, with its address and whether
  it answers. An engine can be renamed, get an icon, be pinned to the top or be switched off, which
  keeps it in the list and out of the header's menu. Its address, access token and namespace can be
  edited without removing it, so its open chat and pins stay; a saved token is only used for the
  address it was entered for. The page checks an engine when it opens, when you come back to the
  window, when one is new or edited and on "Try again", never on a timer. The header's menu leads there with "Manage engines".
- **What an agent sends with `harness::message` shows in full.** It is a message of its own
  between the steps, never folded into them, with the copy button of a reply. The call itself
  only shows while it runs, waits for approval or failed. In older history, a call another
  harness's agent made can stay beside its message until its steps are opened.
- **A new chat can start on another engine.** "Run on" stands at the box of a new chat as soon as
  this browser has a second engine that is switched on. Your message and files go along as the draft
  of a new chat there, with the harness and the model if that engine has them (an agent's own model
  goes first), and the tab opens it. If anything fails you stay, with everything still in the box.
  The folder, agent, memory, permissions, instructions and skills stay behind: the chat gets what a
  new one starts with there.
- **A chat at its usage limit says when it carries on.** Where it goes on by itself once the limit is
  back, its row says "Waits until 23:00" in grey instead of "Limited", and resting on the row says it in
  full. It counts as a chat at work for the Working section, and a snooze holds, since nobody is needed.
  Until the time is known it says "Waiting". A sleeping chat that stops at its limit does not ring.
  "Carry on after a usage limit" in Settings › Chat turns that on or off. Needs a harness with
  `harness::usage-limits::list`; with an older one the row says "Limited", or "Failed", as before.
- **A new chat says what waits for you.** Under the message box: chats that need an approval or an
  answer, runs and chats that failed, and answers not read yet; then where you left off, the
  project's changed files and chats written but not sent. Four rows at most, each opens with one
  click and can be put away, on every device. "See what iii can do" stays for somebody new.
- **One button for what comes next on a pull request.** Its row in a chat's side panel offers
  "Resolve" for conflicts, "Ready" for a draft, "Fix" for failing checks and "Merge" once they
  passed. "Fix" and "Resolve" write the task into the composer and send nothing. "Merge" asks first
  and merges only the commit it named; what is in the way makes it grey and says why. A dismissed
  pull request comes back from "Show dismissed", and "merge when ready" stays readable in a narrow
  panel.
- **Choose the single rows of a chat's side panel.** The folder, the branch, the changed files and
  "Create pull request" each have a tick of their own in the "Sections" list, which a right-click on
  the panel opens too. What has nothing to show says "empty" there, and "Reset to default" also
  brings back what was hidden. A second tab follows at once.
- **A chat prints as a chat.** The browser's Print puts every loaded message on paper, and nothing of
  the console around it: light also from the dark theme, with long code wrapped and wide tables in
  full. It is the chat you used last; a page beside it prints as before. If older messages aren't
  loaded, the first line says so.
- **A new chat says which pull requests wait for you.** With the `github` worker: one whose checks
  failed, one with changes asked for, a question to you, a review asked of you. One row for each
  reason, only of the chosen project and the one it was forked from. It opens the chat it is linked to, else its page.
- **Code follows the theme.** The code editor, code in the chat and the Traces page lie on the chosen
  theme's page, in the theme's own code colours where it brings some and in iii's otherwise, made
  readable there.
- **A message sent while another agent works says whether the agent has read it.**
  Agents read such a message between two steps. Until then it says "waiting to be read";
  when the turn ends first, that it may not have arrived. Claude Code confirms what it
  read; on a message to an agent that can't tell, it only says that it joined the turn.
- **A worker's section in a chat's side panel can be off at first.** `registerContextSection` takes
  `offAtFirst`: the section stands unticked in the "Sections" list and renders only once somebody
  ticks it. The `system` worker's new "Machine" does: processor, memory and disk of the engine's
  machine.
- **Swipe a chat in the list, on a phone or a tablet.** A long swipe to the left archives it, a short one
  shows two buttons: Archive and Snooze, which asks how long. Archived and snoozed chats have the way
  back there. Undo works as from the row's menu, and a chat that can't be archived or snoozed right now
  doesn't have that button. Settings › Appearance chooses what the long swipe and the second button
  do: archive, snooze or pin. It is kept per browser. Up and down still scrolls, and a mouse has
  what it had.
- **A map of your engines.** From the second engine on, Settings › Engines shows this browser, a line
  to each engine that says how it is reached (this machine, network, Tailscale, public, iii Cloud)
  and whether it answers. Click an engine for its details, find one by name, move with the arrow
  keys, zoom with plus, minus and zero. With more than twelve, those that don't answer or refuse,
  and those that are switched off, fold into one card each. A narrow or low window, such as a phone's, shows
  the list alone.
- **The folder picker works with the arrow keys.** They walk from the search field through the
  folders and back, and Enter takes the first match.
- **Ask an agent to arrange the chat rows.** "Show the pull request at the top of each chat": the rows
  change in the browsers that have that chat open, with Undo and Keep, also in Settings, Appearance.
  Undo is back at what you had, also after several changes, a reload and changes of your own on top.
  Nobody can move or hide a chat's status: it always stands at the end of the top line
  (`ade::chat-rows::arrange`).
- **Arrange the chat rows yourself.** Settings › Appearance › Chat rows › Customize puts each item, such
  as the project, the time or the harness, on the line you want, or hides it, with sample chats that
  show the result. Kept per browser; "Compact" rows stay on one line.
- **Skills and MCP servers, on or off.** Settings › Chat has "Skills and servers": one row per
  name with its description, where it comes from and a switch, "On in every project", and a search
  over both. Two skills under one name share a row that names both places. A switched name that is
  no longer installed stays listed until its switch is removed. A server turned off on the MCP
  client page is shown off, with a link there. The row is absent on a harness that doesn't know the
  switches. The page names the installed agents that don't go by them yet.
  The project dialog (new and edit) has the same table with a choice per name: as everywhere (it
  says whether that is on or off), on here, off here, or only in this project, which also switches
  the name off in general.
  In a chat, a skill that is off is not in the `/` menu and no phrase brings it. Its full name does:
  "Use it for this message" sends it along once, and "Switch it on" does that for good. A
  `/skill:…` that was pasted or typed out goes as plain words then, and a line says so.
- **A link to a picture opens the picture over the chat.** It has the viewer's zoom, "Download" and
  "Show in IDE", and is read from the disk each time. Before, a click opened it in the IDE beside
  the chat.
- **Settle a chat.** The check on its row, its menu or the command palette says that it is done. It goes to
  "Settled" at the end of the list, folded, the last one on top, on every device; its files and its
  history stay. Writing in it opens it again. One that still works stands in its place, "Settles when
  it’s done" with "Keep open", and folds away after its turn. An open one says "Settled · Reopen" above
  the message; looking at it changes nothing. Undo takes it back. A pinned chat has to be unpinned
  first, and one that needs you dealt with. Archiving is in the menu now. Needs a session-manager with
  `session::settle`; with an older one nothing changes.
- **A fork goes back into the chat it came from.** "Merge into ‹source›" in a forked chat's menu
  puts what was added there into the source, whose agent reads it with your next message. The
  source shows "Merged from ‹fork›", with a link to it and the text the agent gets. Needs a harness
  with `harness::merge-fork`.
- **How long a sub-agent took.** Its row and its card count while its turn runs and then show how
  long that turn took. Needs a harness that sends the turn's times; without them the row says the
  state.
- **A chat that will settle by itself says when.** After "settle this once the pull requests are merged"
  a line above the message says so, with who set it up and "7 of 10" while it waits for several things,
  and "Don’t" takes it off, after a question. Needs a harness with `harness::settle`; the agent's own words and the numbers
  need one whose `harness::observers::list` has `rule`, `progress` and `made_by`.
- **A link to a chat shows the chat.** In a reply or a message, an address of this console for a
  chat or one of its messages is drawn like an `@session` mention: the chat's name, its state as
  the colour, a preview on hover, and one click goes there. A link with words of its own keeps
  them, and opens here instead of in a new tab.
- **Shared panel width in Settings, Appearance.** One side panel width in every chat: set it in one
  chat and it is the same in the next. Off by default, so each chat keeps the width its panel was
  given, and gets it back when the setting goes off. It counts for this device. Chats side by side
  in one tab keep their own.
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
- **A menu row that is cut off shows in full** on a card beside the rich text composer's menus, for
  the row you are on. Not on a touch screen, where it would cover the others.
- **Finished agents are folded.** In "Related chats" a finished sub-agent moves under "Previous
  agents", with the failed ones counted. One with a chat still at work under it stays above. No row
  moves while the pointer or the keyboard is in the list; a chat that arrives meanwhile waits
  under "Show 1 new".
- **A folded project says when a chat inside needs you.** Its heading shows the most urgent status
  of its chats with the symbol their rows use, and its card on hover the word: a question, an
  approval, a limit, a failure, work. So do folded folders and groups. Folded days and harnesses,
  and "N more" for the chats it hides, show it, too. An archived project says it when a chat in it waits for you. A heading's name has
  the whole line now: its buttons take their room only under the pointer.
- GitHub's notes (`> [!NOTE]`, `[!TIP]`, `[!IMPORTANT]`, `[!WARNING]` and
  `[!CAUTION]`) are drawn as notes with their name and a colour, where a reply or
  a Markdown file showed a quote that starts with the marker.
- **The code of a pull request comes back where you left it**: all commits together and each one
  alone have a line of their own, also after another pull request was open.
- A code block that says which file it is from (```` ```ts src/app.ts ````) shows the file's name and
  symbol over the code, and a click opens the file.
- **The word that makes a model think harder shows what it does.** With a model that knows one
  (Claude's `ultrathink`), typing it frames the message box in color and shows the level in the
  model button, for this message only. The rich text composer lights the word up as well. The level
  is also a row at the end of the picker's effort column: choosing it writes the word in front of
  your draft, choosing another level takes it away. In quotes and code it's an ordinary word, and so
  it is for every other model.
- **Formulas in replies.** Settings, Appearance has "Math formulas", off until you turn it on for
  this device: `$x^2$`, `$$…$$`, `\(…\)`, `\[…\]` and a `math` block are then drawn as formulas
  in the assistant's replies. Prices such as "$5 and $10", `$HOME` and code stay as they are.
  Copying and quoting give what was written, a screen reader reads the formula, and one that is
  broken or not finished yet shows its text. Approvals, questions, the messages you send and worker
  pages show what was written. While it is off nothing of it is loaded.
- **A chat's whole family in one list.** The Context panel's "Related chats" takes the place of
  Sidechats and Agents: the parent on top, then forks (never shown before), sub-agents and side
  chats, newest first, each with its own children under it. A fork's or a side chat's source counts
  as its parent, and one that was deleted says so. Titles follow a rename. The Context tab counts
  the same chats, nested ones too. On a phone one "Chats" chip shows them. Gone from the rows: a
  side chat's message count (a screen reader still hears it), "10m ago", and the icon and colour an
  agent picked for itself, which its chip above the composer keeps. The header counts agents that
  run, no longer those that wait. Hid Agents but not Sidechats? The section shows again, once.
- **A chat with something unsent in its composer says so in the list,** with a pen and a light
  yellow tint. The open chat isn't marked. The X on its row empties the composer, files too, with
  five seconds to undo.
- **The keys a phone's keyboard doesn't have:** while the shared terminal has the focus on a touch
  screen, a row under it has Esc, Ctrl, Alt, Tab, ^C, the arrows and a few characters. Ctrl and Alt
  are for the next key. On an iPhone the terminal stays above the keyboard.
- **A chat an agent started names the chat it came from.** "Started by Fix login bug", where it
  begins: the name is that chat's title of now, and opens it.
- **A new chat in the project of the open one, or without a project, with one key.** ⌃⌘G (Alt+Shift+G
  on Windows and Linux) or Shift+click on New chat starts one beside the chat that is open, without
  asking; with none open, New chat asks as before. ⌃⇧N (Alt+Shift+N) starts one without a project;
  "or start without a project" in a new chat shows that key.
  Both are in the command palette too.
- **A sub-agent's row says which harness runs it.** The harness's logo carries the state as a dot.
- **A chat that only reads says so.** An investigation of Sentinel's is held to the functions it
  was opened with, whatever is typed in it. The line above its composer says "This chat only reads.
  Open a new chat to change things." (session metadata `held_to_reads`, the
  chat's own id, so a fork doesn't say it).
- **A worker can ask a chat to stay where it is.** `iii:stop-following` on the message list stops it
  from going back to its end, for a worker that shows a place further up, as reading aloud does.
- **Fork a chat from any reply.** The new button under a reply, or `/fork` for the last one, makes a
  chat of its own with everything up to there, in the same project and folder. Nothing is sent;
  words behind `/fork` wait in the new chat's composer. The new chat says "Forked from ‹chat›", and
  the reply it was made at shows "Open fork". Needs a harness with `harness::fork`. It is hidden
  in chats whose agent can't go on from an earlier message (`capabilities.fork`).
- **The shared terminal can open files:** with `files`, a path in the output is a link once the page
  has said that the file is there.
- **⌘K and a new chat's list of projects find the ways to add one.** "git", "clone" or "browse"
  shows the matching sources of "Add project"; Enter opens the page there.
- **A default model for new chats.** Settings › New chats has the model they start on, with its
  effort and options, in any harness. A project can have its own. The harness keeps them, so they
  count on every device and for chats a schedule starts; one on iii also for those of agents and the
  terminal. Without a default a new chat starts on the model used last, as before. Shows on a
  harness with `harness::new-chat-model`.
- **`/goal` lets the agent go on until something is reached.** `/goal all tests pass` sends that as
  your message, and after each turn a small model reads whether it is met. If not, the next turn
  starts by itself, at most 25 times. A line above the composer shows the turn, the time, the checks
  and what they cost, with Pause, Resume and Clear; Stop ends the goal too. It waits for your answer
  to a question or a permission, and says why when it pauses. "Try again" after a failed turn lets
  it go on. The turns it starts are marked "Goal · turn 2 of 25" in the chat, not as your messages.
  It needs a harness worker with `capabilities.goal` and the `writing` worker; with an older harness
  the menu says so. Claude Code and other agents keep their own `/goal`.
- **"Steer" above a message shows that it joined the running turn.** A message that started a
  turn has no mark. In iii's own chats, too, and there also while it still waits in the queue.
- **Copy a link to a chat or to one message.** "Copy link" is in a chat's menu in the sidebar, in
  the palette ("Copy link to this chat"), beside the copy button of a message you sent (with a
  mouse; a phone shows no buttons there; both now stand under the message and cover no words) and in the menu under a reply. A link to a message opens
  the chat there and marks it for a moment, also when the message is far up and not loaded yet.
  The link opens on the engine the new tab is on, and gives nobody access.
- **A chat says who started it, when no person did.** Where it begins: "Started by the schedule
  “Morning check”", from the `started_by` the harness records for a worker's send. A saved
  schedule's own chat is listed with the person's chats; other automation keeps to its filter.
- **Archive and pin the open chat by key.** Alt+Shift+S and Alt+Shift+P, on a Mac ⌃⌘S and ⌃⌘P,
  while the chat pane has the keyboard; also in the palette, and shown in the menu of the open chat.
  A chat that waits for you still asks first.
- **"Open diff" in the menu of a file link** shows what the chat changed in that file last. It is
  there only for a file the chat did change.
- **The agent knows which day it is for you.** Messages carry this browser's time zone. Settings ›
  Chat › "Tell agents your time zone" turns it off; the agent then goes by UTC.
- **Contrast, chat width and panel animation in Settings, Appearance.** Contrast follows the device
  (more where it asks for more) or is softer, standard or more; the chat's column is comfortable,
  wide or full; panels take 0 to 400 ms to open. Each counts for this device, like the theme, and
  has a reset. Nothing changes until something is chosen.
- **Find in a chat.** ⌘F (Ctrl+F) in a chat searches your messages and the replies, also those
  that aren't loaded: how many there are, next and previous with Enter and Shift+Enter or, in
  the search bar, ⌘G and ⇧⌘G (Ctrl+G), and Escape goes back to where you were. Pressed again, ⌘F is
  the browser's own search. Older messages need a session-manager with `session::find`; without it
  the bar says that they aren't searched.
- **Edit a queued message while you are writing another.** Its Edit works with words or files in the
  message box: they are set aside, and come back whole once you save the message, press Cancel on
  its row, or it has already gone. The row stays in the list meanwhile. ↑ still opens the newest one
  from an empty box only. With a harness that has `harness::hold_queued` the message also stays in
  the queue, at its place: reload the page in the middle of it, and the message is there, paused.
- **Open changes when a turn finishes** (Settings, Diffs; off by default). Source control opens beside
  the chat when at least 3 files or 50 lines changed in its folder during the turn, in every
  harness, new files included. It stays closed when a panel or a side chat is open beside the chat,
  or a panel was opened or closed there since the turn began; after Stop, a failure or an open
  question; in a window under 1024 px or in the background; for a chat that isn't on screen; and in
  a folder with more than 500 changed files before the turn. The cursor stays where it is.
- **Traces comes back the way you left it, per chat.** Turn "Show in every chat" off for a Traces
  panel and it is that chat's: its filters, search, time range, saved view, tab and the trace you
  opened are there again when you return to the chat, also after a reload, and it lists that chat's
  traces while another chat beside it is in use. Two chats can each have their own.
- **You see which chat sent a message.** One that another chat sent into this chat is folded to
  one line with that chat's name and its first words, so your own messages stand out. The name opens
  the chat, and says its title as it is now. Click the line to read the message in place; copy,
  find in page and "Show in conversation" reach a folded one too. A chat that wrote to itself says
  so. The Markdown export and the handoff summary name such a message as another chat's, not as
  yours. It needs a harness and a session-manager that record the sender (`sender` on the entry);
  older messages look as before.
- **A search hit opens the chat at its message.** A chat found in the palette by what was said in it
  opens with the chat's own search at that message, the words marked, wherever in the chat it is.
- **Regenerate title.** In a chat's menu in the list, and in Conversation details: a small model
  reads the whole chat and writes its name again. It keeps the name when that still fits, and says
  so. While a name is being written, the first one of a new chat included, a light runs over it in
  every open window. Needs a harness with `harness::regenerate-title`.
- **`#` finds pull requests in the rich text composer,** by number or by words of the title, and
  writes the address of the one you pick into the text. They are those of the folder's repository on
  GitHub, in a fork those of `upstream`. That needs the `github` worker; without it `#` lists files
  as before.
- **Several chats at once.** Ctrl-click (⌘-click on a Mac) picks chats in the list and Shift-click a
  range, starting from the open one; Ctrl+Enter and Shift+Enter do the same from the keyboard. The
  menu of a picked chat is then for all of them: pin, snooze, add to a group, archive, with one Undo.
  A chat that waits for you is archived only after a question, one at work stays and is named. A
  plain click or Escape ends it.
- **The empty composer suggests what you might write next.** After a reply it stands there in grey:
  Tab or → takes it as text, on a phone a space or a tap on the hint, Escape or typing is rid of it,
  and nothing is sent for you. On by default with a harness that has `harness::next-prompt`; Settings › Chat turns
  it off.
- **The chat list is there at once after a reload.** The browser keeps the list from the last visit
  and the sidebar shows it, marked "saved 5m", until the engine has answered. A chat can be opened
  from it, nothing else. Titles, folders and times are kept, never an unsent draft.
  Keys and passwords with a known shape are masked in the titles.
  Another project on the same address never shows it; one ADE folder whose engine address leads
  to another engine counts as the same project until that engine answers. Settings › General ›
  "Last chats while connecting" turns it off and deletes it.
- **An agent opens its chat's Traces with a filter.** `ade::workspace::open { screen: "traces",
  traces: { status: "error", last_minutes: 60 } }` opens Traces beside the chat that calls, with
  what the agent wants to point at: `search` or `operation`, `status`, `worker`, `last_minutes`,
  `trace_id`. The page says "Filtered by the agent" and what is filtered for as long as any of it is
  on, and "Back to yours" brings your own filters back. In a panel you are using, or after you
  changed or turned down an earlier one, it only offers the filter. A page in front stays there. The Traces every chat shows never changes.
- **A file link with a short path opens the file it means.** When an agent writes `gate.ts`, or a path
  from its package or the repository's root, and nothing is there in the chat's folder, the one file
  that ends in it is looked for. If several fit, a menu at the link lets you choose.
  The folders the agent worked in before (a command's `cwd`, `cd` and `git -C`) count too.
- **One dialog for everything one can add.** The model picker's +, ⌘K, Settings and the Providers
  dialog open the same one, as in T3 Code: agents on this computer that wait for a sign-in, the main
  agents, model providers, and the rest of the ACP registry, with one search over all of it. On a
  phone it takes the place of the provider pages in the chat settings.
- **Move a tab between panes.** Drop it on another pane to show it there, between tabs to
  reorder them, or on a pane’s left or right edge to split it off. Drag a lone tab by the
  pane’s grip. Drop at the top or bottom to stack panes in one column. Drag the divider
  to change their heights. On touch, the tab menu can also move a tab to a new pane below.
  A tab moved into another chat’s pane goes with that chat.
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
- **Your own keyboard shortcuts.** The shortcuts sheet (⌘/ or Ctrl+/, also under Settings › General ›
  Keyboard shortcuts) changes them: press a row's keys, then the new ones. It says so when they are
  taken, belong to the browser or would only type a letter; backspace takes the keys away, the arrow
  puts the default back. It also lists what the open pages offer, those without keys too. They are
  kept in the ADE's configuration entry (`keybindings`), so every device with this engine has them
  and the file can be edited by hand.
- **A recording can be sent in a message.** A voice memo (M4A, MP3, OGG, WAV) stays with the
  message and its chip plays it, also after a reload.
- **A chat whose agent goes on beside its question reads as working.** A card with
  `keep_working` no longer makes it say "waiting for your answer" while the agent works.
- **`/usage-limits` shows how much of the plan is used.** A panel above the composer has, per
  window, how much is used, whether that is faster than the time passes, and when it is back. This
  chat's account comes first, the others show where there is room. Nothing is sent and no agent
  starts. It works for every agent whose accounts the harness knows (`harness::accounts`).
- **Agents and programs can tell you something.** With the `notifications` worker, what is sent with
  `notifications::send` shows as a toast or a system notice, on the device you are at. A chat's
  menu has **Notifications**: on, off, or only for what you named. A line over the message box says
  when an agent switched them, with Undo.
- **A background picture for the chat, in Settings, Appearance.** A JPEG, PNG or WebP file of your own, kept
  in this browser and nowhere else, without the place and camera a photo carries. The page's colour
  lies over it, as thick as the picture's own colours need for text to be readable, and contrast is
  More while it is there. Approvals and opened calls lie on a solid card.
- **A lock on the send button.** Click the shackle on it, and Enter adds a line instead of sending,
  until you open it again; also with Ctrl+L on a Mac, Alt+L elsewhere, or by resting a finger on the
  button. It belongs to one chat, in this browser.
- **"Add project" is a page of the command palette.** It makes a project from a name, a folder on
  the engine's computer, a Git address, or a repository of yours at a connected service. The
  sidebar, ⌘O, the palette, a new chat's list of projects, Settings and the page without projects
  all lead there. "Edit project" sets the colour, more
  folders and accounts. While a repository is being cloned, a banner above its chat's composer
  shows the progress, also after a reload. What you write there stays, and you can send it once the
  clone is done. "Cancel" stops it; after that, or when it failed, "Retry" clones again and "Remove
  project" takes the project out of the list. "Local folder" works with every harness that has
  projects. The other rows need newer workers: a new project `harness::projects::create-new` and
  the `ide` worker's `shell::repository::create`, cloning `harness::projects::clone` and the `ide`
  worker's `shell::repository::clone`.
- **An approval says which chat asks.** A sub-agent's call waiting for approval also shows in the
  chat that started it. The card there now says "Look into the tests asks", and the name opens
  the sub-agent's chat.
- **"Add project" always shows every source.** GitHub and GitLab are listed without their worker
  too, and before anybody has signed in: `owner/name` (on GitLab also `group/subgroup/name`) is then
  cloned from github.com or gitlab.com with the computer's own Git sign-in. "Connect" opens the
  service's setup, or "Add worker" on the Workers page when the registry has a worker that isn't
  here. What an older harness or IDE worker can't do is shown, disabled, with what it needs. Another
  part of the console can open the page at one source:
  `requestPaletteOpen({ page: 'add-project', source: 'github' })`.
- **A notice while the machine runs out.** An icon in the header says when the engine's machine is
  short of memory, disk or processor, how much is left and what uses the most. It is gone when that
  is over, can be hidden, and stops nothing. It needs a `system` worker with `system::trouble`.
- **A file link in a chat has a menu.** A right click on it offers "Download", which saves the file
  on the computer the browser runs on, and copies its path, whole or from the chat's folder. On an
  archive, a disk image or an installer a plain click opens the menu, since the IDE has nothing to
  show of them. A picture the agent names by its path on the machine is a link of this kind too.
- **Several pictures in one message can be stepped through.** The viewer has arrows, on the keyboard
  too, and says which of how many it shows. `ImageViewer` takes `steps` for it, and `loading` while a
  picture is still being fetched.
- **An eye on a pull request the chat watches.** It stands on the pull request's row in the side
  panel, and a click ends the watch. On one that isn't watched, "Watch for changes" in the row's
  menu writes the request into the composer and sends nothing. Needs a GitHub worker with
  `github::pr::watch`.
- **Earlier updates fold in a chat that waits.** In a chat that watches something in the background,
  a short reply to a background event ("Still waiting for CI") folds behind one line, "4 earlier
  updates", once a newer reply to the same observer or kind of event replaces it. Answers to you,
  questions, replies of 120 characters or more, pictures, files changed with the edit tools, failed
  calls, failed turns and an observer that stopped or loses events stay. Off by default: Settings ›
  General › Chat › Fold earlier updates, per browser.
- **A table in a reply can be copied.** Point at it (or reach it with the keyboard; on a touch screen
  the button is always there) and a button under its last column copies it as Markdown, CSV or HTML,
  or as aligned text for chat apps. Markdown and HTML keep links, bold and code; CSV and the aligned
  text hold the words, and what a spreadsheet would run as a formula arrives in CSV as text. Works in
  worker pages' Markdown too.
- **A chat can be read by ear.** Who speaks is a heading for every message, so a screen reader can go
  through the chat from one to the next, and the first message is always there to go to. A finished
  answer is said once, up to about 600 characters of it; the headings inside a reply come below its
  speaker's.
- Alt+Page Up and Alt+Page Down go to the previous and the next turn of a chat, also while you type.
- **Go through the chats by keyboard.** Ctrl+Shift+] and Ctrl+Shift+[ open the next and the
  previous chat of the list, Alt+Shift+1 to 9 the first nine. On a Mac they are ⌃⌘], ⌃⌘[ and
  ⌃⇧1 to 9, because ⇧⌘] and ⌘1 belong to the browser there. They also work while you type, and
  the first two are in the palette.
- **The chat you were in is there to read at once after a reload**, marked "saved 5m", until it has
  loaded. The browser keeps the last 30 messages of the last ten chats for up to 7 days: what was
  typed and what was answered, as text, never calls, their results, files or pictures. Keys and
  passwords with a known shape are masked. A chat that is deleted or archived leaves it. The same
  switch turns it off and deletes it.
- **The chat's header says where the chat belongs: project / parent / this chat.** The parent is the
  chat a sub-agent or a side chat belongs to, the one it was forked from, or the one whose agent
  started it. A click opens it, and it folds to "…" when there is no room. The project starts a new
  chat in it. The title opens the chat's menu, the same as in the list, with **Conversation
  details** in it; a double-click or F2 renames the chat in place. A chat that a schedule started
  says so behind its title and opens the schedule. The project's chip under the header is gone.
- **Two pages: Pull requests and Issues.** What you wrote, what waits for your review and what is
  assigned to you, on every connected service, in one list: grouped, searchable, in the order you
  choose, with one word for what holds a pull request up. A service that can't be read says why above
  the list and keeps its last rows. A row opens beside the list: description, people, labels, checks
  and the conversation, as the service has them; an address pasted into the search opens the same
  way. The code has its files, their diffs in your diff settings, the conversations at their lines
  and one commit at a time. When somebody pushes meanwhile, the commit you read stays until you load
  the new one.
  The pages show whatever a worker
  offers as `<worker>::items::list`; without such a worker they say so. Filters come from a menu or
  are typed (`label:bug author:me -label:later`), and a set of them can be saved under a name, the
  same in every browser. What a service can't filter by is grey and says so.
- **A worker can put a button under a reply.** `host.chat.registerReplyAction` adds one after "Copy
  reply", with the reply's text and the place it is drawn in, such as for reading it aloud.
- **A chat without a project shows the folder the harness made for it** with its first message
  (`fs_scope { root, own: true }`), in every open window, and on hover in the list. The next new
  chat doesn't start in it. "Start a new chat" with another agent goes on in it, without a project.
  A title or a model written before the console has heard of the folder no longer removes it.
- **The shared terminal can be searched:** `find`, `endFind` and `canFind` on its handle.
- **A new chat can get a git worktree of its own.** Settings › Chat › "New chats in their own
  worktree" (off by default), or a project's own choice in its dialog. The first message makes the
  worktree beside the repository, on a new branch from the newest commit of the default branch, and
  the chat works there, in the same subfolder. A line in the chat names the folder and the branch,
  and says when the remote could not be reached or local commits stayed out. The message shows at
  once, with "preparing worktree"; Stop ends the wait and gives it back. If making the worktree
  fails, nothing is sent and the text goes back into the composer. A folder that can have none is
  used as it is, and the chat says why, unless it is in no git repository at all. The worktree does
  not become the next chat's folder, and the chat stays in its project. When the worktree is gone,
  the chat says so and waits for another folder. Needs a harness whose chat settings have
  `worktrees` and an IDE worker with `shell::worktree::create`.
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
- **Secrets are found with `$`, like skills.** In the new message box `$` also lists the secrets this
  chat keeps and those you have saved, by name, with "Add a secret…" as the last row. A saved one
  says where it is kept, and you type it on the card when the agent asks. In the message and in what
  was sent, a secret shows as a chip with its name; what the agent reads stays the same sentence. The
  new message box now also catches a pasted key, as the usual one does.
- **A file link in a chat can open in a window over the chat.** Settings › Chat › "Open file links in"
  offers "Panel beside the chat", as before and still the default, and "Window over the chat". The
  window leaves the panel beside the chat as it is. Its "Open in panel" button moves the file it
  shows there; Escape, a click outside, "Add to Chat" or leaving the chat closes it, and unsaved work
  asks first. A phone always uses the panel. A page in such a window gets `transient` in its
  `PageRenderProps`, and `reportShown` to say what it shows.
- **Queued messages wait for you after a restart or a Stop.** They stay in the queue, in their
  order, marked Paused, and go out with Resume or your next message. With a harness that cannot
  hold them, a restart sends them and a Stop puts them back into the composer, as before.
- **What is left of the limits, and of the context, in a chat's side panel.** Two more sections, off
  until you tick them in the "Sections" list: "Limits" says what is left of the week, and opened of
  the five hours, with the time each starts again, for the account the chat runs on: Claude
  Code's, Codex's or Antigravity's. "Context window" shows the number of the header's chip, and the
  two stay the same while a turn runs. Which account it is, the harness says: Limits need
  one whose `harness::accounts::list` takes a `session_id`.
- **Your own CSS, in Settings, Appearance.** Typed in by hand, for this device: colours, borders,
  corners, letters and shadows for replies, your messages, the list of chats and the text you are
  writing. Nothing else can be reached or set, so approvals, questions and dialogs always keep their
  look, and nothing in it loads an address. The settings say how many rules are in use, and why a part
  was left out. It needs a browser that knows `@scope`.
- **Put a prompt aside, and get it back in any chat (rich text composer).** ⌘S, or Ctrl+S, keeps the
  draft with its files in this browser; in an empty box it brings it back. A prompt leaves the stash
  only once its chat has saved it.
- **Open a related chat beside this one, or in its place.** A click opens a sub-agent or a side chat
  beside this chat, the parent or a fork in the main chat; the card says which. ⌘ click (Ctrl
  elsewhere), ⌘Enter or a middle click takes the other place, and the row's menu, also on a right
  click, offers both.
- **Choose whether a message joins the running turn or waits for its end.** Settings › Chat ›
  Follow-up behavior: Steer (the default, as before) or Queue, per browser. Mod+Enter does the
  opposite for one message (Mod+Shift+Enter if you send with Mod+Enter). A waiting message has
  **Send now**, which sends that one alone, also into the running turn, and leaves the others as
  they are. When the agent doesn't say whether it took it, the message stays in the list and says so.
  Needs a harness with `harness::send_queued`.
- **Draw on a picture before you send it.** The pencil on an attached picture opens it large, to
  draw lines, arrows, boxes and short texts on it. Closing it paints them on, and the painted
  picture takes the attached one's place: the agent gets that one, not the original. Opened again
  before sending, every mark can still be moved or taken away, until the page is reloaded. A
  painted JPEG no longer holds its place and camera.
- A Markdown block in a reply (a README, a prompt, the text of a pull request) has an eye in its head
  that shows it as the finished text.
- **The end of the chat says what it waits for,** in every harness: "Waiting on 2 sub-agents and 1
  command", with a clock, Details and Stop, or "Running" for a dev server nobody waits for. A
  sub-agent that asks you something comes first, and a usage limit stands there with its buttons.
  When you have scrolled up, the button that jumps to the end says it too ("Waits for you",
  "Waiting"). It takes the place of the background tray and the sub-agent chips above the
  composer, which stay with a harness that has no `harness::waiting::list`.
- **A new chat asks which project it is for.** With several projects, New chat opens a list with the
  one used last on top: Enter takes it and the cursor is in the composer. Letters search projects,
  folders and their paths, Escape takes the marked one, and what is pasted goes into the message.
  A new chat you already gave a project keeps it: that one is marked, and Escape changes nothing.
  "No project" is always in the list and no longer decides the chats after it. With one project or
  none nothing is asked, nor from the "+" on a project. Without a project the page offers "Add
  project" and "Start without one". Settings › Workspace › "Ask which project" turns it off for
  every browser. New chat in the command palette now opens what the New chat button does. The quick
  dialog keeps what you wrote when New chat is pressed again or the list of models changes.
- **A switch for ACP version 2 with Codex** in the acp-client settings form (`protocol_v2`, on by
  default): off makes the built-in Codex speak version 1, as every other agent does.
- A code block that says which file it is from (```` ```ts src/app.ts ````) shows the file's name and
  symbol over the code, and a click opens the file, at the lines it names (`src/app.ts:12-20`).
- **A file that is not in the saved draft says so.** When a file could not be stored, or the session
  has lost its copy and the page no longer has the bytes, its chip in the composer reads "not saved"
  or "attach it again", with the reason on hover. A page that is about to change waits until such a
  file is removed. Before, the draft went on without it and the chip looked as if it were there.
- **A sub-agent's chat says where to write.** Under a sub-agent's chat that nobody can write to,
  "This is a sub-agent's chat. Write to Fix login." names the chat that started it, as it is
  called now, and opens it. Any other read-only chat still says "This conversation is read-only."
- **Turn into project.** The menu of a chat without a project makes a project of the folder it works
  in, with one click: named after the chat, in place, and the other chats without a project in that
  folder come along. Only for a folder of the chat's own, not for the one that chats without a folder
  share.
- **Themes.** Settings, Appearance has one theme for light and one for dark: iii's own look, which
  stays the default, or Grove, Ocean, Ember and Iris. Worker pages follow without a new version. The
  console opens in the theme's colours at once. A theme is colours only, and each one is checked as
  it is painted: text, buttons and status colours stay readable, also for people who can't tell red
  from green.
- **↑ in an empty box brings back what you sent (rich text composer).** ↑ again goes further back in
  this chat, ↓ forward, and past the newest the box is empty again.
- **Type or paste from anywhere, and it lands in the chat.** A letter or a paste that no field takes
  goes to the end of the draft of the chat used last. A worker's page keeps keys of its own with
  `data-page-keys` or `aria-keyshortcuts` and marks a card for a secret with `data-private-entry`
  (`ade/injectable-ui`).
- **What an agent opens is shown beside its own chat.** `ade::workspace::open` for the browser, the
  IDE or any page registered with `belongsTo: 'chat'`, called from a chat, opens it as that chat's panel and leaves every other chat and the
  active tab alone, unless a tab already shares the page. New `conversation_id` input for agents in
  a shell (`$III_SESSION_ID`), `belongs_to` to override whose a page is, `chat_panels` in `list`.
  For such a panel the answer has no `tab_id` and no `column`. A sub-agent's panel is its own and
  stands beside the chat it is part of too.
- **A schedule's chat says that it waits for its provider.** Where the harness runs a message again by
  itself because no answer came through, the chat's end says so and when, with "Don't wait" and
  "Try now", and the failure's card asks for nothing. Where a new sign-in is needed it says that. Needs
  a harness with `options.carry_on`, and a message sent with it.
- **`/compact` waits its turn.** Sent while the agent works, it stands in the queue and runs
  when the answer is done; what you send after it is read when the conversation is compacted.
  **Send now** compacts at once, beside the running turn, as before. Stop ends a compaction.
- **Notices about chats.** With a harness that has `harness::notices`, the ADE says when a chat is done,
  has failed, has reached its limit or needs you: as a toast while it is in front, as a system notice
  while it isn't. The harness decides once for all your devices, so one of them rings, and what you
  settle on one goes away on the others. The chat you are looking at gets no toast. Settings ›
  Notifications has sound, notifications, both or off for each device, **Only when a chat needs me**, and
  **Show chat names in system notifications**, which is off at first. Where the harness knows a function that reaches
  your phone, **Phone** and **Quiet hours** are there too. With an older harness every browser rings its
  own bell, as before.
- **The effort one step up or down with a key.** `Ctrl+Shift+.` goes one level up and
  `Ctrl+Shift+,` one down, with Control on a Mac too. `⌘⇧/` still goes round in one direction.
- **`$` and `:` for skills, in the rich text composer.** `$` lists your skills alone and puts in the
  one you pick, as `/skill:` does; prices such as `$5` open nothing. `:` puts the text of a skill
  into the message, for you to change before it goes out. Enter waits while it is read, and if you
  write on meanwhile your words stay as they are.
- **A chat you wrote but never sent stays in the list.** It leads the list in yellow, with its first
  words, and survives a reload with its text, files and settings. New chat always gives a fresh one.
  The X on its row discards it, with five seconds to undo.
- **"Edit from here" on your own messages.** The chat goes back to before that message, and its text
  and files return to the composer. What came after isn't lost: a line at that place brings it back,
  and then leads to the other part. Files on your computer stay as they are. Offered where the engine
  and the chat's agent can go back (`harness::go-back`), not while a turn runs.
- **A chat that waits for something only you can do says so at its end:** "Waiting on you", with the
  agent's words for it ("Wake the Mac"), a clock, Details and Stop, apart from what goes on by itself.
  Needs a harness with `harness::waiting::needs-person`.
- **A new chat shows how its worktree is set up.** While the worktree is made, a card under the
  message shows each step with its time: fetching the base branch and checking out the files, with
  git's own percent. "Work locally" goes on in the project's own folder, and Cancel stops it, takes
  back what was made and returns the message to the composer; Stop does the same. When it fails, the
  card says why and offers another try; the message stays where it is until you choose. After a
  reload in the middle the card is there again in the chat you have open, and the message goes out
  once the worktree is ready; another chat goes on when you open it while its worktree is still
  being made. Otherwise, and over plain `http` from another device, the message waits in the
  composer, and sending it uses the worktree that is there. Needs an IDE worker with
  `shell::worktree::setup::get`; with an older one "preparing worktree" stays.
- **Drag a chat onto another project.** Let go on the project's heading or between its chats, it moves
  there; over "No project" it leaves its project, and a chat in a group leaves that too. Undo takes it
  back. "Move to project…" in a chat's menu opens a list with a search now, by name or folder, with or
  without accents. When a move fails, it says why; before, the chat went back without a word.
  "Also work in the project’s folder" there opens the chat and changes its folder too, from the next
  message on.
- **Stop a sub-agent from the list.** A sub-agent at work has a Stop button on its row and in its
  menu, on a touch screen in the menu alone. It stops the agents under it too. One that finished in
  the meantime is no error.
- **Drag a chat from the chat list into a message.** Dropped anywhere on another chat, it becomes the
  same `@session` chip the `@` menu makes, where the caret is. Pinned chats and a project's chats
  are still rearranged by dragging them within the list.
- **Your own themes from a file.** Settings, Appearance, Your themes takes theme files from iii, VS
  Code and T3 Code, and exports them. Only colours are read; own CSS is left out and no address in a
  file is opened. A broken or too big file says so and changes nothing. The ADE worker keeps them in its
  data directory, so every browser that uses this server has them; which one is used stays up to each.
- **Panels belong to their chat.** A browser or IDE panel opened from a chat is that chat's: switch
  chats and it leaves with it, switch back and the same panel is there, at its width. Two chats side
  by side each have their own. "Show in every chat" in the pane menu keeps a panel whichever chat is
  on screen. Panels already open stay in every chat. A worker page joins in with `belongsTo:
  'chat'`; every other page stays shared. `tabs.follow_chat: false` in the `console` configuration
  switches it off.
- **The console can speak another language than English.** Settings › Appearance has "Language":
  English, German, or what the browser asks for. It is kept on this device. So far most of the
  settings' General page is translated; everything else stays English, and so do chats, code and
  what goes to an agent. The language files are part of the console, and no outside
  service is asked. How to write a text: `ade/web/LANGUAGES.md`.
- **An action in the message box can finish its words before a message is sent.** What a worker draws
  with `registerComposerAction` gets `sending`: `send()` does what the Send button does, and
  `finishFirst(finish)` lets a dictation write its last words into the draft first.
- **A chat's running servers.** Its side panel lists the programs that listen on a port and were
  started from the chat or its sub-agents. A click opens one in iii's browser beside the chat, its
  button stops it; what this chat didn't start is only stopped after a question. One that ended by
  itself stays with its last lines until you close it. Archiving a chat says which servers go on;
  deleting it stops them too, unless you take the tick away. Needs an IDE worker with
  `shell::servers::list`.
- **A whole chat can be copied or saved.** "Export" in a chat's menu copies it as Markdown, downloads
  it, or downloads it with its sub-agents; the command palette has the first two. It is the whole chat,
  also what isn't loaded, and what a worker keeps out of the raw view of its calls stays out here.
- **A file added to a message again takes the place of its older copy** when a page says which file
  it is (`host.chat.compose({ files, sources })`), at the same spot in the text. Undo brings the
  older one back. Files you drop, paste or pick yourself all stay.
- **You say which workers' pages the ADE loads.** Started with `--allowed-ui-workers state,kanban@1.4.0`
  (or `III_CONSOLE_ALLOWED_UI_WORKERS`), it loads only what these workers add, and its own pages. The
  list holds until the next start, and the settings show it. Without it nothing changes.
- **A chat has an address of its own.** `#/chat/<session id>` opens the ADE around that one chat:
  no chat list and no workspace tabs, the chat's name as the page's title. It survives a reload and
  works as a bookmark. Files, terminals and side chats open beside the chat there and never touch
  the shared workspace layout. A link to another chat goes to that chat's address, and Back returns.
  "Return to main window" is in the chat's header menu. The page changes only once a message on its
  way out, a file and the draft have arrived, and says so when they don't.
- **Share a reply from the phone.** "Share…" in a reply's menu hands its text to the system's share
  sheet, so it goes to any app without copying. It shows where the browser has one, which needs https.
- **What comes back to a chat at a time stands in one place.** With a `cron` worker that shows a
  chat's schedules, the reminders its agent set are in the side panel's Schedules section beside
  the saved ones, and no longer under Observers. A worker's section can take over the observers of
  the functions it names (`observes`); they go back to Observers when it is hidden or away.
- **A chat that is tried again because its provider was away doesn't look failed in the list.** Its row
  says "Waits until 12:15" in grey, and resting on it "No answer came through. Tries again at 12:15".
  It doesn't turn to "Failed" between two tries, a sleeping chat doesn't ring for them, and once the
  last one is over the row says "Failed" also if you had opened the chat before. Where a new sign-in is
  needed it says so at once, since that is yours to do. Needs a harness whose `harness::usage-limits::list` answers `provider_waits`.
- **New chat in this folder.** The menu of the folder row in a chat's side panel opens a new, unsent
  chat that works in the same folder, also when that is a worktree. It gets no worktree of its own.
- **Start in background.** Cmd+Enter (Ctrl+Enter elsewhere) in a new chat sends the message and opens
  the next new chat at once, with the same project, model and agent. Cmd+Alt+Enter does it
  too, also where Cmd+Enter is the send key and in a chat that has started. On a phone it stands in
  the composer's menu. The chat is in the sidebar from the first moment, and a line says when it has
  started, with Open. One that could not start says why and keeps the message and its files as its
  draft.
- **A reload no longer loses a new chat's first message.** While the chat was starting, its files
  uploaded or the harness had not answered yet, the message was only on the page. It is now kept
  with its files, and is back in the composer after the reload unless the harness has it already.
- **A star on every model.** A click on it makes the model a favorite, or takes that away. There
  is no limit of five any more. A favorite belongs to the harness it was starred in; the ones you
  already have stay, and are shared by every harness that offers the model.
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

- **A draft that is only a file stays when you press ↑ or Edit a queued message.** Without words
  it counted as empty, and the queued message took its place.
- **A file you take out of a draft and bring back with an undo arrives.** Taking it out had deleted
  its stored copy, and the message then pointed at a file that was gone. It is stored again now.
- **A folder dropped on a chat says that it can't be attached.** It became a chip like a file's, but
  its content couldn't be read. Files dropped with it are attached as before.
- **"Action required" lands on its card.** Pressed right after scrolling, it could stop with the card
  outside of the view.
- **The times of a Traces tab no longer show through the tab in front of it.**
- A link in a reply that leads nowhere (`[Note](obsidian://…)`, `[Note]()`) is text. It looked like
  a link, and a click opened the console a second time in a new tab.
- **A reply no longer loads a picture from another site by itself.** `![x](https://…)` in any text the
  ADE draws as Markdown (a reply, a tool's result, a diagnosis, a Markdown file's preview, a worker's
  page) became an `<img>`, so an agent talked into writing one sent whatever the address spelled out
  to that site. The picture is now the file chip with its host beside it and, once the reply is
  written, a "Show picture" button; nothing is asked of the host before the tap, on hover neither, and
  the tap loads that picture only.
  A picture of the ADE's own origin, `data:` and `blob:` show as before. The address decides, as the
  browser reads it: `//host`, `https:/host`, `name@host` and another port are other origins. A signed
  storage link is one too.
- **What you type after a click on a file's chip goes behind the chip.** The click selects the chip, and
  each letter then landed at the very front of the message, so "please" read "esaelp". The same for a
  function and a command you had mentioned.
- **A call that waits for your approval shows the function and the request that will run.** The card
  writes the function id under the title, also when it is collapsed, and marks the agent's description
  with "Agent says:". The function and the request are the approval gate's: where they differ from what
  the agent wrote, the card shows what the gate holds and says that long values may be cut and secrets
  masked. The end of a cut value comes from the transcript only when it stands in the same place there.
  What the agent wrote is a click away, under that name. "Show raw" has the whole request behind a
  preview, also the folder scope the harness adds and the values a worker's own card hides, long lines
  wrap, a JSON text stays as it is sent, and a preview that draws nothing gives way to the request. A
  line above the buttons says which function "approve always" allows, and in which chat.
- **A chat let go right after it was dragged stays where it was dropped.** Without a last move of the
  pointer it went back to its old place.
- **The composer's `@` menu finds names with spaces.** It closed at the first space, so `@Fix login`
  could not find a chat, a ticket or a file by its whole name. It now stays open as long as a found
  name contains what was typed; in ordinary prose it closes and Enter sends, as before.
- **A jump far back in a long chat costs less.** Finding old text or following a link to an old
  message loads everything in between. Putting 1,000 turns together took 11 seconds of computing,
  and takes a tenth of one now.
- The ADE's pages tell the browser not to look up the hosts of their links at rest
  (`X-DNS-Prefetch-Control: off`); Firefox still does on hover.
- **One Escape does one thing.** With text marked in a running chat, Escape hid the Copy and Ask in
  side chat bar and stopped the agent too. Now it only hides the bar, and the next one stops the
  agent. Escape while a tab is dragged only ends the drag, and in Safari the Escape that ends an input
  method's composition no longer stops the agent.
- **The browser no longer translates the console.** Chrome and Edge put elements of their own where a
  page's texts were. The console then went white on the next change, for example when a turn ended.
  It now asks them not to translate it. An agent still answers in the language you write in.
- "Approve always" on a sub-agent's call is stored in the sub-agent's chat, so it stops asking there.
  It was stored in the open chat. In any chat, if it can't be stored, the card says so and the call
  keeps waiting. A call of the open chat was approved once and announced as approved always.
- **A question for your approval stands at its own call.** A call that was approved on another device
  asked again when the chat was opened. When a model used a call's id again, or a
  sub-agent's call had the same one, the question could stand at the wrong call or not show at all.
- **Saving a worker's settings keeps what changed elsewhere.** The form wrote back the whole entry
  as it was when it opened, so a value an agent, a terminal or another device had changed since was
  put back without a word. Save now reads the entry again and writes only what was edited in the
  form. A setting changed on both sides shows both values, and nothing is written until one is
  chosen. In Settings an open form also takes in such a change at once, and keeps the edits in it.
  The provider settings beside the model picker save the same way.
- A footnote's number in a reply leads to the note and back again, and a link to
  a heading leads to the heading. Each of them opened a second console in a new
  tab.
- **A pinned chat stays in the list, however old it is.** Pinned was built from the sessions the list
  had read, so a pinned chat left it once 200 newer ones were there.
- **The clean-up of answered side chats no longer lists every chat.** On opening and after each
  break in the connection it read all sessions, a page at a time, to find the few it looks after.
  It asks for those alone.
- **The files under a reply are the ones that changed.** An edit that failed or was refused is no
  longer listed there with its line counts, nor is the part of a batch that didn't go through.
- **Keep on a question's side chat writes only its own mark.** It wrote the side chat's whole
  metadata back, so anything another writer stored in that moment was lost.
- **Many rows at once no longer leave the chat empty for a moment.** After a reconnect, or in a tab
  that was away, a chat that follows its end showed a frame or more without any row.
- **Search finds a chat however old it is.** The palette asked session-manager, which reads every
  conversation, and then dropped each answer that was not among the 200 sessions the sidebar had
  loaded: "No results" for a chat that is there. An older chat now shows with its matched line and
  opens like any other, among the best 100 matches (30 before). Conversations archived with
  `session::archive` and side chats stay out, as before. A search also no longer starts over with
  every token another chat streams.
- **Older messages that load above no longer move what you read** when the first reply hands its
  agent's name to an older one.
- **The chat list goes on past the newest 200 sessions.** It ended there, sub-agents and side chats
  counted, and nothing said that there were more. Scrolling down near its end now reads the next 200,
  and "Show older chats" does where the list is too short to scroll. A project whose chats are all
  older says "No recent conversations" until they are read.
- **Small messages no longer wait on their way through the console.** The relay
  between the page and the engine let the system hold one back until the last
  was acknowledged, about 40 ms on Linux. On both of its sides they now go at
  once.
- **An open hint no longer uses up the Escape.** With the mouse on a button whose tooltip showed, the
  first Escape only closed the tooltip, and the agent went on until the second. It now closes the
  tooltip and does what Escape does there. So do a picture's previews, in the message box and in a
  reply.
- **A finished call keeps its row when a later one has the same id.** Some models use the ids of an
  earlier turn again. The later call then took the earlier one's row away and showed its result.
- **A file that changed in nearly every line no longer freezes the console.** Its diff compared each
  old line with each new one: 3,000 re-indented lines took two seconds, 6,000 ten, 20,000 minutes,
  with the whole page standing still, in the chat, the IDE and every worker page. After 1,000 edits
  only the lines both sides have are compared, which is quick and gives as good a diff. What still
  needs more than 3,000, like a long file sorted anew, is shown as removed, then added.
  Above some 6,000 changed lines, or 25 of 1,000 characters each, the changed words aren't marked.
  A line above the diff says so. In a file with many long lines those have no code colours. A file
  that is this slow to compare is edited above its diff instead of in it.
- One Mermaid diagram with a theme colour Mermaid can't read no longer makes every later diagram show
  its source until a reload.
- **A diff pasted into the message box is sent as it was pasted.** Its `+ ` lines were read as a
  list and written back as `- `, so the agent got added lines as removed ones, and other lines lost
  some of their indent. A list with a `+ ` line in it stays text now, too, sent as written.
- **The message field takes the cursor when something asks for it, also on a phone.** In a chat nobody
  had written in yet it stayed out with touch. New chat itself leaves a phone's keyboard down, as
  opening a chat does.
- **A text button is readable in the dark theme.** "Retry" on a function call that
  didn't load and "Try again" in the cloud panel were in the blue of a filled button, too dark to read
  there. They have the accent's text colour now, as a glyph or an id has. The light theme stays as it was.
- **A copy that fails says so.** When the browser didn't allow it, most copy buttons did nothing, and
  pasting gave what had been copied before. A message in the corner says it now. A screen reader
  hears a copy that worked, also one from a menu. Claude's sign-in and the traces said "copied"
  either way; the traces' buttons say it only when it's true now.
- **An Enter right after a reply is no longer ignored.** After each turn the chat looks whether its
  folder is still there, and cannot send meanwhile: 50 ms, or a second on a busy machine. An Enter in
  that time, or a click on Send, did nothing and the message stayed in the box. It now goes as soon as
  it can, as it does while a chat is still loading. It stays in the box if the folder is gone or
  another one by then, or after a Stop.
- **A chat picked in the palette opens in the workspace the palette switches to**, and so does "New
  chat". A chat page there went back to the chat it had shown last. "New chat" also stays while a
  chat picked before is still being read.
- **A jump to a message ends at the message.** Going to one far up, from a trace or a link, could end
  several messages beside it: the rows around it get their real height only once they are drawn, and
  an older page may land above. The list now holds the message in the middle until that is done, or
  until you scroll.
- **A Mermaid diagram no longer loads anything from another site.** A node's `img`, an actor's `icon`
  and `url()` in a style or in `themeCSS` were fetched while the diagram was drawn, though the
  finished one never shows them.
- **A chat in a git worktree lists only its own changes.** "Changes" in the Context panel also named
  the files somebody had changed in the project's own checkout, as if the chat had. Other
  repositories of the project are still listed, now always under their folder's name.
- The sign-in window of an ACP agent says that the agent's own command can close by itself once the
  agent is signed in, and to quit the command if it stays open after that. With acp-client's change that stops
  such a command, a person no longer has to quit one that stays open, as pi's terminal does after
  `/login`; an older acp-client, or a command whose screen does not change, still needs it.
- A call whose arguments the agent wrote beside `function` shows them. The card said the request was
  empty.
- **Hide whitespace changes the diff that is open.** It kept showing the old one until it was
  opened again.
- **Arabic and Hebrew read from the right.** Each paragraph, heading, list, quote and table in a
  message takes the direction of its own words, also when it opens with an English name; while a
  reply is written, a block changes sides once at most. List markers and the bar of a quote stand on
  the right with it. Code, file paths, options and links in English stay in order from the left;
  so does code in the composer. A chat's title does the same in the sidebar and on its tab, and one
  that is too long shows its beginning and fades at its end. Text that runs from the left looks as
  before.
- **A reload opens the chat again that was open.** The chat pane came up with an empty new chat
  instead.
- **No permission mode shows before it is known.** While the first read ran, and after it failed, the
  composer showed "Manual", whatever the chat's mode was. It now says "Loading" and asks again until
  `approval-gate` answers. A change that was refused, or that got no answer and doesn't hold, says so
  in a line above the composer beside the mode that does. The default mode in Settings says "Loading"
  too.
- A message with only a picture or a file is sent without an empty text block, which made
  Anthropic refuse every later turn of the conversation.
- **Dismissing a question of Claude Code or another agent tells that agent.** The X in the notice
  above the message box closed the question silently, and the agent waited for an answer for ever.
  Where a question needs an answer, there is no X.
- **No "1 more" that hides a single chat.** Under a project a fourth chat stood behind a line as tall as
  itself. It shows now; from the fifth on it is "2 more".
- The context pane names a sub-agent once when its title is its display name.
- **"Last hour" in Traces goes on listing new traces.** A time range stopped at the moment it was
  picked, so under a "Live" badge nothing that started later was ever listed until you picked it
  again.
- In a conversation opened again, the row of an ACP agent's tool call or sub-agent has its name
  while its result is not fetched yet. It showed the function id and the raw arguments until it was
  opened. A row whose arguments are not fetched either still shows the function id.
- **A model that has only an id shows its version with a dot.** `claude-sonnet-5-6` from a provider
  that gives no name read "Sonnet 5 6"; it is "Sonnet 5.6" now. A date or a size in an id stays as
  it was.
- **A chat that finishes while you are elsewhere no longer misses its mark.** With another change on
  the way at the same moment the list overlooked it, and the chat looked as if its reply had been read.
- A sub-agent renamed after it started, by itself or by you, shows its new title in the chips
  above the composer, on its card and on its task. They kept the name it was spawned with.
- A call, a thought or a batch of calls that you opened in a chat is still open
  when you come back from another chat. One you closed stays closed.
- **A sent message no longer comes back as a draft.** Sent while its draft was still being saved, or
  after a save whose answer got lost, a message stayed in the session as an unsent draft and was
  back in the composer after a reload.
- **On a phone, an address opens its page in front.** `#/workers` opened the page beside the chat and
  left the chat on screen. A page an agent opens beside the chat still leaves the chat on screen.
- **A call that fails says why.** Creating a session, compacting and other places could show
  "[object Object]" for a failure. All of them use one helper now, which gives a plain sentence even
  when the failure has no reason.
- **Backspace deletes everything that is selected, also with a skill, a mention or a file in it.** It
  took only that one and left the words, so select all and Backspace didn't empty the composer.
- **The setup wizard no longer blames the key when listing the provider's models fails.** A provider
  rejects a key by answering with no models; when its `refresh_models` fails instead
  (`provider/upstream_unavailable`), the Connect a model step said "returned no models for this key"
  all the same, and sent the person to paste a key that was fine. With no HTTP answer
  (`models fetch failed: …`: no network, a proxy, TLS) it now says "Could not reach <provider> to list
  its models: <the provider's error>" and to check the machine's connection; when the API answered with
  an error (`models fetch http 429 …`), "<provider> did not list its models: <the error>" and to try
  again in a moment.
- **A message sent before the permission mode has loaded waits for it.** The composer names no mode
  until it knows it; it showed "Manual" until the mode was read, and also when it could not be. A
  message also waits for a mode you just picked, and the last one picked is the one that holds. When
  the mode can't be read or set, or the gate doesn't answer within 10 seconds, nothing is sent, the
  text goes back into the composer and the chat says why; the next message asks again. Without the
  approval gate nothing changes.
- **On an iPhone the text stays where it is when the finger lifts.** Rows that turned out higher or
  lower than expected while you scrolled were made up for all at once afterwards, and the chat jumped
  by up to a third of the screen.
- **A tap in the phone composer's row gets its click in Safari's engine.** The composer kept the
  keyboard open in a way that made WebKit drop the click of the same tap, on "+", the model or Send.
  It keeps the keyboard in another way now.
- Chat waits for the Harness worker to connect after installation and clears a
  previous installation error when the worker connects from outside the console.
- **Enter sends a pasted text that ends in `/word`, `@word` or `#word`.** It opened the menu, and Enter
  put its first entry into the text instead. The same for a waiting message taken back to edit. The
  menu opens once you write on.
- **What you write while a new chat is still starting is saved.** Words typed right after the first
  message, and files attached then, were gone after a reload.
- **A permission mode changes in every window.** `approval-gate` says when a chat's settings changed
  (`approval::on-settings-changed`), so a chat that is open twice shows a mode that was picked in the
  other window, and a pick that was stored late. An older gate doesn't say so. The mode is then read
  when the chat opens, after a break, when a pick fails, and when an answer speaks of another mode; a
  pick that got no answer and is stored later shows once the chat is opened again.
- **What you write in a new chat while its first message is still on its way is kept.** It was only
  on the page until the next change, so a reload lost it.
- **No empty space above a reply that was fed no memory.** The memory worker notes the bank also when
  it recalled nothing, and the reply got a header line with nothing in it.
- **Running times are right on a device whose clock is off.** How long a thought took and how long a
  sub-agent has been running were counted from the host's start time to the device's own clock, so on a
  phone three minutes ahead both were three minutes too long. The console now learns the host's clock
  from the events that arrive anyway.
- **A message you just sent keeps its bubble.** It could lose its background until a reload if its
  movement was cut off right at the start.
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
- **A file in the home folder opens from a chat.** `~/.claude/CLAUDE.md` in a reply was looked for
  inside the chat's folder. It now opens from the home folder of the machine the IDE runs on. Needs
  the `ide` of this version.
- **A disabled switch, checkbox or radio button looks disabled.** It was dimmed only by a style that never
  applied to it, so it looked like one that can be used.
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
- **A tab you never clicked in no longer silences the others.** Browsers allow no sound before the first
  click. Such a tab waited for it while it held the turn to ring, and no other tab could ring when a
  chat finished. A sound that would come more than ten seconds late isn't played any more.
- **Chat lines written almost together no longer swap places.** Two entries stored a few milliseconds
  apart (an agent's notice and the empty-turn line, a burst of imported messages) could show in the
  wrong order until a reload, because the chat listed them as their events arrived. It now follows
  the stored order.
- **A click in the chat list opens the chat you aimed at.** Sorted by activity, a row could move away
  just before the click, which then opened its neighbor. The order now waits while the pointer moves in
  the list or the keyboard walks through it.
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
