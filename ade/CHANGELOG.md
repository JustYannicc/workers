# Changelog

## Unreleased

### Changed

- **Code wraps** instead of running out of the block, with a button per block to switch it off.
  The language and the buttons stay in view while a long block scrolls by.
- **A long message of yours folds** to its first lines, with "Show full message" to open it.
- **The time, the copy and the changed files stand once per turn,** under its last reply, when the
  agent is done. Every reply on the way had a line of its own.
- **What a message names stands out as in T3 Code.** Files, folders, skills, functions and chats are
  coloured names with their symbol instead of grey boxes; a file is called by its short name, with
  its path in the tooltip. Links are blue. Inline code, quotes, tables and the colours in code
  blocks take T3 Code's values.
- **The chat is easier to read.** Text, headings, lists, tables and code have T3 Code's sizes and
  spaces, and what belongs together stands together. Text follows the size set in the browser.
- **A story preview has an origin of its own**, as has every page a worker serves under `/ui-files`.
  It is no longer a page of the console, so `localStorage`, `sessionStorage`, cookies and IndexedDB
  are not available inside a story; one that uses them without a guard shows an error or stays
  empty. A picture, sound, video or font of a type the stories worker does not know (`.bmp`, `.wav`,
  `.ogg`, `.mov`, `.eot` and the like) no longer loads inside a story. If you opened
  stories before, clear the browser's cache once after the update: files it kept can leave a preview
  empty. Behind a proxy that signs people in with a cookie or HTTP login a preview can stay empty,
  and clearing the cache does not help there.
- **Claude Code installs from the ADE.** Ticking Claude Code in setup on a computer where it is
  neither installed nor signed in installs its CLI, with no terminal and no Node.js, and signing in
  to a Claude account installs it first when it is missing. The Claude Code provider's own screen
  (the model picker's Claude Code page) has an "Install Claude Code" button in its Sign-in card, and
  once the CLI is there it shows the command that signs in, by the CLI's path. All three need a
  `provider-claude-code` that can install it; with an older one, or when the install fails, the ADE
  shows the command, now Anthropic's own installer instead of npm.
- **Providers have a dialog of their own.** Who serves iii's models, their settings and adding
  one: from the picker's +, Settings and ⌘K. "Manage models" is about models alone now: which ones
  are starred, and the five that stand first. It does so for every harness. A model you never use can be
  hidden from the picker in its provider's settings, or for another harness in Settings › Harnesses.
  Every browser on the same engine follows that choice. Each adds its old list once. A chat on a
  hidden model keeps it. xAI's notice about its last model lookup stands in xAI's settings.
- **A row in the chat says what happened in the worker's words, and links to the thing.** A
  renderer's `rowSummary` title now leads over the agent's description, which follows on the
  same line, and may name a chat, a file, a worker's page or a web address to click (`link`). A failed call
  whose summary has no line of its own keeps its reason. `@iii-dev/console-ui/row-words` gives a
  worker the state of a call (declined and stopped included) and the sentence for it.
- **A chat that moved to another agent shows both.** Where the line said "Switched from Codex to
  Claude Code", it now has their logos and the models that answered: "Codex · GPT-6.3 Astra →
  Claude Code · Opus 5.6". Until the new agent has answered, only its name.
- **Sub-agents no longer push your chats off the list.** The sidebar lists the 200 newest
  conversations, and the sub-agents and side chats beside them no longer count, a workflow's
  included. Older ones come with "Load more" at the end of the list, and the number on a group counts
  its conversations only.
- **"Hide whitespace" means what it means in git.** Spaces, tabs and line ends don't count wherever
  they stand in a line, so `foo(a,b)` and `foo(a, b)` are the same; a hard space still counts.
  It only looked past the start and the end of a line before.
- **An agent settles where a worker's new page opens before it writes one.** The iii app doesn't show
  an ADE page and the ADE doesn't draw a native screen, and the skills said neither. When the person
  didn't say, the agent looks at where the conversation comes from: in the iii app it makes the native
  screen, and in the ADE it lets the person choose.
- **Without a connection the console can still be read.** A note says that it is reconnecting, in
  place of the card that covered the whole page. What you write stays in the message box, and
  nothing goes out by itself. A click that needs the engine fails at once instead of being done
  minutes later, and a chat's name and model can't be changed. Tabs and splits are saved once the
  connection is back.
- **More long results wait until you open the row.** Shell commands, database queries, browser
  snapshots, GitHub diffs, memory searches, batches and other long lists now join file reads.
  The closed row still shows the same exit code or count. Update `session-manager` first so
  results with pictures stay whole, including pictures inside a batch.
- **"Needs you" in the chat list,** in indigo and with T3 Code's icon, for a chat that waits for
  something only you can do ("Wake the Mac"). It stands apart from "Working" and "Waiting", and an
  approval or a question comes first. A sub-agent's shows on its main chat too. Needs a harness with
  `harness::waiting::needs-person`.
- **A stray click beside a dialog no longer throws away what you typed.** Once a text field in it
  was changed, a click beside the dialog and Escape leave it open, in the console and on every
  worker's page; the X and Cancel close it as before. Take the text back, and the click closes it
  again. Search fields don't count, and a dialog that asks by itself still does. A new name for a
  folder waits in the folder menu when that closes.
- **Traces asks the engine for nothing while its pane is covered.** Behind another tab of its pane,
  or in a phone's hidden column, it went on reading the list, the strip and the open trace up to
  once a second. It keeps what it shows, and catches up once it is back if anything changed. The
  open trace is no longer read in a hidden browser tab either. The Activity strip rests as well: it
  drew 60 times a second also when nothing moved, and now only while something does and is on screen.
- **Each browser tab of the console has its own layout.** What you open, close, move or resize in one
  no longer changes the others; messages, chat states, the chat list and settings stay live in all of
  them. A new tab starts as the one used last. An agent's `ade::workspace::open` shows in the tab used
  last, and once that one is closed in one that is on screen. A page can tell which tab it is in:
  `host.windowId`.
- **An unsent draft keeps its files where they stand.** After a reload, in another chat and back, and
  when you go on writing here what you began in the iii app. Before, they moved to the front, and
  so did those of a queued message when you opened it to edit it.
- Switching a conversation to a model the router no longer lists is refused while
  `context-manager` only remembers its limits, as it is for one it knows nothing about.
- **The model's name stays readable in a narrow composer.** In the message box itself the harness
  is only its logo (its name is in the tooltip), and the decision model and memory are icons. The
  agent and the effort fold earlier than before, one after the other, and the permissions give up
  everything but their word.
- **A line map beside a chat.** One line for each message you sent: hover to read it and the reply to
  it, click to go there, arrows for the next and the one before. The lines in view are brighter.
- **Update `ide` together with the ADE.** The chat's side panel asks the `ide` worker which repository
  on GitHub a folder belongs to (`shell::scm::repository`) and no longer reads the remote's address
  itself. Beside an `ide` up to 0.13.24 it shows no repository and no pull requests for the folder.
- **A model's name in the picker comes first.** In Line and T3 Code's style it has the row to
  itself: where two providers serve the same model, the provider stands under the name, and a long
  name takes a second line. In Classic the provider stays beside it and gives way first.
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
- **The `/` menu lists everything at once, best match first.** In a chat with Claude Code, Codex or
  another agent it has the agent's own commands and your skills; before, it had only the first. The
  exact name comes first, then names that start with what you typed, a word inside a name, a part of
  one, a close spelling, and descriptions last; accents don't matter, and what can't run now is at
  the end. Enter takes a command whose name has what you typed; a close spelling only once you move
  to it, so a path such as `/tmp` stays a path. Behind other words it offers what works there, your
  skills and `/model`. It opens with what it already knows, says when nothing
  matches or a list could not be loaded, and a list that lands late no longer moves the highlighted
  row. Enter right behind the last letter takes the whole word, here and in the `@` and `#` menus, and
  never a row that the word is past by now; on a busy computer some of it stayed in the message.
  A skill that an agent has just written is in the open menu at once. A skill in a draft from
  before a reload is attached again instead of going out as bare words.
  Each skill says where it comes from: this project, you, a worker or a kit (needs an
  iii-directory whose rows have `source`). `/Compact` works like `/compact`, and `/compact` with
  files attached keeps them and says why it did not run.
- **On an Android phone, Back closes what is open.** The topmost picture, dialog, sheet, menu or
  sidebar drawer goes first, and the page stays; Back left the page before. Settings keeps its own
  steps back. The traces page's menus and dialogs don't do it yet, nor do the message box's `/` and
  `@` menus.
- **Three styles for the model picker.** Classic is the one you know, with the thin column of
  harnesses and, where a model has a choice, its context size; on a phone it stays the sheet with
  each provider's models, and the harnesses stand over them. Line shows harness, model and effort
  in three columns with one line through what is set, and a dotted one to what you only look at.
  T3 Code's has T3 Code's own look. Change it in the picker's last line or in Settings › Appearance;
  it changes at once, and on every device.
- **A chat's name is right again after a break in the connection.** Names on screen are read
  again then, as a rename may have been missed.
- A pull request the console can't read with `gh` says how many of its checks run, failed or passed
  too, from the engine's own reading. An older `harness` only gives the word.
- **The models you use come first.** A harness with many models shows your starred ones, in the
  order you give them, the ones you used last there, and then the newest of each line. All the
  others are one row below. You can star as many as you like; Classic shows the first five.
  A search goes over all.
- **A break in the connection no longer reloads the console.** After a network change or a sleeping
  laptop the page stays, with what was written, the open dialog and the place in the chat, and
  reads again what it may have missed; workers' pages open anew after a break of a second or more.
  It reloads as before when the engine or the ADE was started anew, on a saved engine, and when
  something is unsaved, so the browser asks.
  A draft that another device sent meanwhile leaves the message box, and what was written on both
  is joined.
- Enter that finishes a word in an input method (Japanese, Chinese, Korean) no longer runs the
  palette's first result.
- **A chat whose folder is gone stays where it is.** Opening it, or sending in it, used to move it to
  the default folder, and the next message then worked there. Now nothing is sent, the text stays in
  the composer, and a notice above it offers "Check again", "Choose folder" and "Go on without a
  project". A folder that is back is noticed at the next message. A new chat still starts in the
  default folder when the one it was given is gone, and now says so. Messages that were already
  queued are the harness's and still run.
- **Update `ide` together with the ADE.** The chat's side panel asks the `ide` worker which repository
  on GitHub a folder belongs to (`shell::scm::repository`) and no longer reads the remote's address
  itself. Beside an `ide` up to 0.13.24 it shows no repository and no pull requests for the folder.
- Enter that finishes a word in an input method (Japanese, Chinese, Korean) no longer runs the
  palette's first result.
- **Chats have no description any more.** Conversation details no longer edits one, its recent ones
  or "Let the agent keep it up to date", and the command palette shows and searches a chat's name
  only. Names work as before, and a chat that has a description keeps it in the store, unread.
  "Session descriptions" stays in Settings only on a harness that still writes them, to turn that
  off.
- **Chat names come from the harness.** The console no longer asks the chat's own model for a
  heading. It shows the first words, marked as provisional (`title_by: "client"`), until the
  harness names the chat with a small model. With an older harness a new chat is named after its
  first turn.
- **Shared parts have names a style can use.** A button, a menu's row, a dialog or a card says what it
  is (`data-iii-part="menu.item"`), so a style changes it without knowing how it is built. What a
  person has to see to approve, to answer or to stop carries a mark of its own. New tokens for the
  height of rows, the space between groups, the line between rows and how the chosen one is marked.
  Their defaults are today's values, so only two things look different: the chosen row in the Workers
  page's list is a little stronger, and in the searches of Settings and the Workers page it steps up
  once more when the arrow keys reach it.
- A double click on inline code in a reply marks all of it, a command or a branch, not one word of it.
- **A whole path with a line opens from running text.** Reviews and compilers write
  `/repo/src/greet.ts:12-15` without backticks. A chat now shows it as `greet.ts:12-15`, with the
  whole path on hover, and a click opens the file at that line.
- **One picker for the harness, the model and its options.** The composer's model button opens
  one picker for all three: the harnesses in a thin column, their models beside them, and with
  those the effort, speed and other options of the current model. It searches all harnesses and
  works by keyboard alone. It says what a switch of harness does to the chat before you click, and why something
  can't be changed. The separate harness button is gone.
- **A new chat asks what to build in the project.** "What should we build in shop?" replaces the
  logo, the headline and the line under it. The project's name opens the project picker, on a phone
  too, and "or start without a project" stands under it. The composer starts a little over the
  middle and keeps its place whatever appears under it.
- **A call nobody worded shows the function's title.** Where a row had only the function id, it shows
  the `metadata.title` the worker published, such as "Skip only the next run"; the id is on hover and
  in the opened row.
- **The model's name stays readable in a narrow composer.** In the message box itself the harness
  is only its logo (its name is in the tooltip), and the decision model and memory are icons. The
  agent and the effort fold earlier than before, one after the other, and the permissions give up
  everything but their word.
- **Folder and branch leave the composer once a chat has started.** The row above the message box is
  there while you choose them, and goes with your first message. It comes back when that message
  was refused, and when the folder can't be reached. A chat keeps the folder it was
  started in; one that was started without gets a folder once, in the Context pane. The pane says
  which it is, under Project, and has the branch; "Change branch" in the palette leads there.
- A pin or an archived chat shows in every open chat list of the tab at once. Two lists side by side
  each kept their own, and the last one to change saved over the other.
- **The permissions are in sight on a phone too.** They stood only inside the "+" sheet. An icon
  beside the "+" now shows the mode, and a tap opens the choice. Each mode has an icon of its own:
  a shield for Manual, one with a check for Auto, a crossed-out one for Full.
- **A long reply costs less while it is written.** Blocks that are finished keep what was drawn; only
  the last one is read again as text arrives.
- **Personal details are covered until you point at them.** The email, username, organization and
  account ID of a sign-in, IP addresses, and the address of an engine on another machine show made-up
  text under a blur; the real text is not in the page. Point at one to read it; a click or a tap
  keeps it shown. Tooltips and the raw output of the engine's worker lists no longer name them, and
  the button that opens a Claude Code sign-in is no link any more, since a browser shows a link's
  address with the email in it.
- The caret stays where it is in a draft whose files stand in another order than they were attached,
  and a file that is gone costs the draft's other files neither their places nor themselves. A chat
  you never sent has its files in the same places in a second tab, and Stop saves them in theirs.
- **One set of logos.** A harness, the service behind it and its models show the same logo in the
  same colours in the composer, the chat, the sidebar, the pickers, Settings and setup. Codex was a
  blue cloud in one place and OpenAI's mark in another. The logos are T3 Code's, and the ACP
  registry's for other agents; they ship with the console, which never loads one from the internet.
  In the sidebar an agent the console doesn't know shows the logo it brings instead of a letter.
  In a reply's header the model's logo now stands beside the model's name. The console serves
  their notices at `/NOTICE.txt`.
- **On a phone, Return starts a new line, and the send button sends.** With the default
  send key Return sent, so half-written messages went out. A keyboard attached to a phone or tablet
  still follows the send key chosen in Settings.
- **A phone's keyboard leaves names, commands and addresses as typed.** The one-line field
  the console and the worker pages share no longer starts with a capital or gets corrected: `npx`
  became `Npx`, and the command failed. Answers, notes and other sentences keep both.
- **Folder and branch leave the composer once a chat has started.** The row above the message box is
  there while you choose them, and goes with your first message. It comes back when that message
  was refused, and when the folder can't be reached. A chat keeps the folder it was
  started in; one that was started without gets a folder once, in the Context pane. The pane says
  which it is, under Project, and has the branch; "Change branch" in the palette leads there.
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
- **The permissions are in sight on a phone too.** They stood only inside the "+" sheet. An icon
  beside the "+" now shows the mode, and a tap opens the choice. Each mode has an icon of its own:
  a shield for Manual, one with a check for Auto, a crossed-out one for Full.
- **Broadcast mode, for a stream or a shared screen.** It paints over the emails, phone numbers, IP addresses, keys,
  passwords and amounts of money it finds in chats, code, tool output and worker pages, and over your
  own words, and blanks pictures, terminals and embedded pages. Pointing at a detail doesn't show it.
  Turn it on in Settings › General › Privacy, from the command palette or with `⌃⌘H` (`Alt+Shift+H`);
  a badge shows that it is on. Copied and sent text stays as it is. It looks for
  patterns, so it misses some.
- **The chat list starts with one row:** Search, the view options and New chat. The first chat
  stands right below it, where three rows and a heading were. "New project" (or "Add folder") and
  "Import chats" are the last rows of the view options.
- **An ACP agent's requests follow the permission mode in the composer.** With an acp-client
  that follows it, Manual, Auto and Full count for the requests Codex and the other ACP agents send, and set Codex's
  own mode too. The agent's mode menu says whether the permission mode sets it, and the
  permission picker says what Manual and Auto mean for such an agent. Where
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
  A message waits until a mode picked just before it holds. When that mode was refused, the
  message stays in the box.
- **A long output is fetched when its row is opened.** A chat page brings a brief of it: enough for the
  closed row's exit code or count. A result that arrives while the chat is open comes as a brief, too.
  Opening a group no longer fetches every output in it. A renderer agrees for its functions with
  `rowFromBrief`. Failed and running calls and pictures shown in the chat come whole as before,
  and so does everything from an older `session-manager`.
- **Settings › Chat › Auto-compact: where Claude Code chats compact** while no size
  applies to all: at 400k, Claude Code's own size on models with a 1M window, or only
  at the model's limit. A size for all chats, a project or one chat now holds for
  Claude Code chats too.
- **What the agent did reads as quiet lines.** One call is one line without a card around it; several
  are a line that opens to their list. A long list stays about ten lines high and scrolls by itself.
  What waits for your approval keeps its card, so it stands out.
- **The Console proves it changes secrets for the person.** The `/ws` proxy adds the `secrets`
  worker's manager token to the page's `secrets::set`, `access`, `import` and `delete` calls. A
  `secrets` worker from before the token gets the calls unchanged. Update the ADE before
  `secrets`: with an older ADE, a newer `secrets` refuses to store a key from the Console.
- **A chat whose folder is gone stays where it is.** Opening it, or sending in it, used to move it to
  the default folder, and the next message then worked there. Now nothing is sent, the text stays in
  the composer, and a notice above it offers "Check again", "Choose folder" and "Go on without a
  project". A side chat, which stays in its chat's folder, only has "Check again". A folder that is back is noticed at the next message. A new chat still starts in the
  default folder when the one it was given is gone, and now says so. Messages that were already
  queued are the harness's and still run.
- **The line you read stays where it is** when the pane changes its width, a picture above it
  arrives or older messages load. New text is followed again once you come back down to the end.
- **A chat whose worktree was cleaned up gets it back.** Its next message makes the worktree again, in
  the same place and on its branch, and so does "Bring it back", which the notice above the composer
  has in place of "Check again".
  "Try again" after a usage limit does the same. With a harness that has `harness::move-to-worktree`
  it goes on in the folder the chat has then; an older one goes on in the folder of the turn that failed.
  Getting a worktree back needs an `ide` worker with `shell::worktree::restore`.
- **What you attached stays in your sentence.** In a sent message a picture's or file's chip stands
  where you put it, with its name and the picture itself, small. One tap opens it. Before, all chips
  moved to a row above the words. The same after a reload and in a fork, and in the message box.
- **The agent takes the picture you point at in your sentence.** "Make [shop.png] look like
  [bikes.png]" reaches it as one sentence with both names, and each picture comes with its name, in
  the order of the sentence. The console writes `@attachment(id="…")` where a chip stands, as the
  iii app does, for every agent that says it reads it (`attachment_mentions`); for others a file goes
  between the words. Before, the pictures came last, without a name, in the order you added them, and
  with two screenshots the agent often took the wrong one.
- **The model's button says the level by its name.** "Default (Medium)" is "Medium" there. Where
  the model doesn't say which level is its default, the button says nothing; the picker still says
  "Default". Who serves the model and how it is paid for has no button of its own beside it any
  more: it is the picker's last line.
- **On a phone, pulling the conversation down puts the keyboard away.** It covered half of what one
  wanted to read back. The draft stays.
- **Functions and Observers draw less, and their ages keep counting.** A call on the bus draws the row
  it belongs to, not the whole list, and "12s ago" or "in 4 min" moves on by itself.
- **A new chat has one quiet row under its message box,** on a phone too: the machine when there are
  several, the branch, and the permissions. The row above the box is gone there, since the headline
  names the project, or it is in the row while there is no project yet. With the first message the
  row goes, and the permissions are where they were: in the box.
  "Change folder" in the palette opens the headline's picker.
- **"Current checkout" or "New worktree" for one new chat.** The row under a new chat's box says which
  of the two it gets, and changes it for this chat alone, whatever the settings say. Shown where the
  harness has `worktrees` in its chat settings and the IDE worker has `shell::worktree::create`.
- **A mentioned chat shows its title as it is now.** Rename a chat and every `@session` pill and
  its preview card say the new name at once, in every open tab; delete it and the pill stops being
  a link. Before, a pill kept the title it had read until it was drawn again. A title that is
  cleared goes away too, also in the chat list, where the old one stayed until a reload.
- **The composer says what really holds for permissions.** A chat on Claude Code showed iii's
  "Manual", "Auto" or "Full", which have no effect there: Claude Code has a mode of its own. The
  composer now names that mode in its place, "Skips prompts" when Claude Code asks for nothing. A
  chat on iii with no approval worker connected showed nothing; it now says "No prompts", and a side
  chat of another agent's chat says "Same as its chat". A click leads to the setting that decides,
  the project's or the general one, or to the workers page, and the tooltip says which.
- **Another engine's worker pages load once you trust that engine.** Each saved engine or iii Cloud
  computer in Engines has a "Trust this engine" switch, off to begin with, also for the ones you
  already saved. Until it is on, the IDE, Kanban, the microphone and the settings forms workers
  bring stay out of that engine's tabs, and the console says so. Chats, traces, workers and the
  ADE's own settings work as before.
- **Tables, documents, slides, notebooks and e-books named in a reply open with a click.** A name
  in backticks such as `data/orders.csv` or `plan.docx` had no mark and stayed plain code. An
  ending alone, as in "export it as `.csv`", is no longer taken for a file.
- **A first visit asks for fewer files.** The console reads `/runtime` once instead of three times as
  it opens, fetches its icons and its manifest when something shows them rather than ahead of time,
  and loads PostHog's code only where telemetry runs. Offline, an icon that was never shown is
  missing; the console itself opens as before.
- A new file in the chat has the same colours as every other diff.
- **The console draws less.** It is built with the React Compiler, so most parts draw again only when
  something they show has changed.
- Opening the console no longer installs `voice` in the background. Click the
  microphone in the composer to install it and start dictation.
- **"Scroll to end" in a chat you've scrolled up.** The button that said "latest" is a small round
  pill now, and the command palette calls it the same. Pressing it no longer takes the caret out of
  the message box, so a phone's keyboard stays open.
- **A new workspace opens with the chat alone.** Traces no longer opens beside it; it is still
  in the pane menus and the command palette. A saved layout stays as it is. A
  console whose layout was never changed has none saved, so it opens with the chat alone too.
- **A chat opens where you left it.** Also after a reload, and in older messages that aren't loaded
  yet. A chat left at its end opens at its end. The place is kept in this browser tab only.
- **A call the turn left without a result no longer wears a green tick.** It says "No result: the
  turn ended first". One that ended while the chat was closed or offline is known to be over and
  loads its result when opened. A refusal by a rule or the chat's policy reads as declined.
- **A closed call shows its command without the passwords and tokens in it.** Its row reads
  `API_KEY=••• make`, and so do the background list, a running monitor's card and the preview of a
  chat to import. An argument named `password` or `api_key` reads `•••` too. The common forms are left
  out, not every possible one. Open the call to see the whole command. A call that waits for your
  approval looks as before.
- **Pages show their data sooner with many workers installed.** The console read every function the
  engine has several times while a page opened, 3 MB each time with 7,000 functions, and the page's
  own data waited behind it. It now asks for the few functions it needs. The whole list is read
  when somebody opens the `@` menu or the palette, and once for the Traces pane, after the page has
  loaded.
- **A command in a terminal no longer makes every open console read the list of workers nine times.**
  Each `iii call` is a worker that comes for a moment and goes. The console now reads that list once
  for all its parts, and waits until the coming and going has settled.

### Added

- GitHub's notes (`> [!NOTE]`, `[!TIP]`, `[!IMPORTANT]`, `[!WARNING]` and
  `[!CAUTION]`) are drawn as notes with their name and a colour, where a reply or
  a Markdown file showed a quote that starts with the marker.
- A code block that says which file it is from (```` ```ts src/app.ts ````) shows the file's name and
  symbol over the code, and a click opens the file, at the lines it names (`src/app.ts:12-20`).
- **Line breaks, raised numbers and parts that fold in a reply.** A reply that uses `<br>` in a
  table, `<sup>`, `<sub>`, `<kbd>`, `<mark>`, `<b>`, `<i>`, `<u>`, `<code>` or `<details>` shows
  them drawn; until now the tags stood there as text. Only these, never with an attribute: every
  other tag stays text.
- **Find in a chat.** ⌘F (Ctrl+F) in a chat searches your messages and the replies, also those
  that aren't loaded: how many there are, next and previous with Enter and Shift+Enter or, in
  the search bar, ⌘G and ⇧⌘G (Ctrl+G), and Escape goes back to where you were. Pressed again, ⌘F is
  the browser's own search. Older messages need a session-manager with `session::find`; without it
  the bar says that they aren't searched.
- **A search hit opens the chat at its message.** A chat found in the palette by what was said in it
  opens with the chat's own search at that message, the words marked, wherever in the chat it is.
- A Markdown block in a reply (a README, a prompt, the text of a pull request) has an eye in its head
  that shows it as the finished text.
- **A chat can be read by ear.** Who speaks is a heading for every message, so a screen reader can go
  through the chat from one to the next, and the first message is always there to go to. A finished
  answer is said once, up to about 600 characters of it; the headings inside a reply come below its
  speaker's.
- **Workers bring commands of their own.** A function with a `command` in its metadata is in the
  `/` menu while its worker runs, with the worker's name beside it. It gets what you write after
  the command and answers with words for the composer, which you send yourself, or a line in the
  chat. When iii, the chat's agent or another worker has the same name, it is written
  `/worker:name`. How to add one: the skill `ade/commands`.
- **A Claude Code session that starts in a terminal can go on in the chat.** Above the usage at the
  end of the chat list, the ADE says that Claude Code is open in a terminal, with what the session is
  about, and asks once: **Continue here** opens it as a chat, **Not now** leaves it. With the list
  hidden, a marked button under New chat has the same question. The notice's menu stops the
  question, and Settings › Chat › New Claude Code sessions brings it back. Needs a
  `provider-claude-code` with `claude-code::terminals::list`.
- **You see which chat stopped a run.** "Stopped by Fix login bug", with the name to click, in
  place of the general notice.
- **Doing what a pull request or an issue needs, on its page.** Comment, answer, review, approve,
  close, change title, text, labels and people, turn auto-merge on or off, and merge: with a second
  click that names the commit, the branch and the method. Only that commit goes in; when somebody has
  pushed, nothing is merged. A page shows what your account may do, and says why something is grey.
  When no answer comes back it says that it may have been done, looks, and never repeats it by
  itself. A comment, a review or an answer you
  began is kept on this device until it is sent. Whatever a change does besides stands beside it, and
  where the worker says it has to be asked, saving a text or choosing labels and people asks too.
- **The send button goes on where a chat stopped.** After Stop, an error or the step limit, and
  with nothing written, it shows a play sign: one click and the agent goes on, in every harness,
  and paused messages follow. Write something and it is Send again. At a usage limit it tries
  at once, with the model and account picked by then. It stays away while a question or an approval
  waits. Needs a harness with `harness::resume`.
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
  same in every browser; an agent can ask to read them (`ade::saved-views::list`). What a service
  can't filter by is grey and says so.
- **The issues page reads Jira.** An issue looks as it was written there, and the filters you saved in
  Jira stand among your saved views. An issue that is moved to another project stays open under its
  new key, with what you had begun. A comment only the team may read is marked "Internal", in Jira
  and in GitLab, and no longer folded away.
- **The pull requests and issues pages say what was changed from them.** One quiet line names the last
  change, and a click shows all of them, where a worker writes them down.
- **A default merge method** in Settings, under "Repositories": merge, squash, rebase, or the one you
  selected last on this device. A project can have its own, in its dialog; the row names the projects
  that differ. A method the repository doesn't allow is never offered.
- **A notice while the machine runs out.** An icon in the header says when the engine's machine is
  short of memory, disk or processor, how much is left and what uses the most. It is gone when that
  is over, can be hidden for now or for good on this device (Settings › General › Machine warnings
  brings it back), and stops nothing. It needs a `system` worker with `system::trouble`.
- **`/compact` waits its turn.** Sent while the agent works, it stands in the queue and runs
  when the answer is done; what you send after it is read when the conversation is compacted.
  **Send now** compacts at once, beside the running turn, as before. Stop ends a compaction.
- Alt+Page Up and Alt+Page Down go to the previous and the next turn of a chat, also while you type.
- **A Claude Code history continues in Claude Code.** Import conversations offers **Continue in
  Claude Code**, on by default, when `provider-claude-code` can take a session over. The chat opens
  with the history, reasoning and sub-agents included (not its pictures, nor what `/rewind` took
  back), and works as one that began in the console. A session still open in a terminal shows in the
  chat as it goes; type `/bg` there to go on with that same session from the chat. Turn the box off
  to import a copy, as before.
- **The chat you were in is there to read at once after a reload**, marked "saved 5m", until it has
  loaded. The browser keeps up to 30 messages from each of the last ten chats for up to 7 days.
  Only chats in the saved list of the 200 newest can keep their text. The copy includes what was
  typed and answered, never calls, their results, files or pictures. Keys and
  passwords with a known shape are masked. A chat that is deleted or archived leaves it. The same
  switch turns it off and deletes it.
- **Menu opacity in Settings, Appearance.** Menus and popovers can let the page shine through, from solid,
  which stays the default, down to 40 %. The settings say from where on quiet text can be hard to read.
  Dialogs, approvals, the composer and a menu that takes a key stay solid; so do all with more contrast, or when the device asks
  for less transparency.
- **An issue of Jira can be changed from the page,** where its worker lets you: moved, with what Jira
  asks for on the way, given to one person or nobody, and its title, text and comments written anew.
- **Which build runs, at a glance.** A debug build of the ADE, a page from its development server,
  or a pre-release of the ADE or its engine says so at the top left: "Dev", "Alpha", "Beta", "RC", or
  "Preview" for any other kind, with the corner in that build's colours and the tab's icon to match.
  Hovering it names the versions that are known. A stable release looks as before. `GET /runtime`
  carries the ADE's `version`, with `+dev` behind it for a debug build; the
  engine's comes from `engine::health::check`. The artwork is T3 Code's.
- **Share a reply from the phone.** "Share…" in a reply's menu hands its text to the system's share
  sheet, so it goes to any app without copying. It shows where the browser has one, which needs https.
- **Choose what your queue does after a restart.** Settings › Chat › Queue after a restart: Wait for
  me (the default) or Go on, for every device. With Go on, an answer that the restart cut is
  finished first and the queued messages follow, once the agent is back. What you stopped still
  waits for you. Needs a harness whose chat settings have `queue`.
- **Stop a sub-agent from the list.** A sub-agent at work has a Stop button on its row and in its
  menu, on a touch screen in the menu alone. It stops the agents under it too. One that finished in
  the meantime is no error.
- **Share into iii from an Android phone.** The installed console is in the system's share sheet: a
  picture, a link, text or files wait above the message box, where you add them to a message or
  discard them. Nothing is sent by itself. A share is kept for a day after you added it, in case the
  message is lost. It needs https; iPhones offer this to native apps only.
- **The agent knows which day it is for you.** Messages carry this browser's time zone. Settings ›
  Chat › "Tell agents your time zone" turns it off; the agent then goes by UTC.
- **A schedule's chat says that it waits for its provider.** Where the harness runs a message again by
  itself because no answer came through, the chat's end says so and when, with "Don't wait" and
  "Try now", and the failure's card asks for nothing. Where a new sign-in is needed it says that. Needs
  a harness with `options.carry_on`, and a message sent with it.
- **Open a related chat beside this one, or in its place.** A click opens a sub-agent or a side chat
  beside this chat, the parent or a fork in the main chat; the card says which. ⌘ click (Ctrl
  elsewhere), ⌘Enter or a middle click takes the other place, and the row's menu, also on a right
  click, offers both.
- **A chat says who started it, when no person did.** Where it begins: "Started by the schedule
  “Morning check”", from the `started_by` the harness records for a worker's send. A saved
  schedule's own chat is listed with the person's chats; other automation keeps to its filter.
- **An approval says which chat asks.** A sub-agent's call waiting for approval also shows in the
  chat that started it. The card there now says "Look into the tests asks", and the name opens
  the sub-agent's chat.
- **See how a handover went.** The chat shows one line with the agents, models and the outcome.
  Open it to see what the new agent received, what stayed behind and why a move failed.
  If the chat cannot move, the console can offer a new chat with the draft and its files.
- **A file named with its lines opens there, and a folder opens too.** `src/a.ts:12-15` in backticks, a
  file named in the label of a link and the files under a reply open with a click. A folder such as
  `src/lib/` is shown in the IDE's file tree. Needs the `ide` of this version for folders.
- **A default model for new chats.** Settings › New chats has the model they start on, with its
  effort and options, in any harness. A project can have its own. The harness keeps them, so they
  count on every device and for chats a schedule starts; one on iii also for those of agents and the
  terminal. Without a default a new chat starts on the model used last, as before. Shows on a
  harness with `harness::new-chat-model`.
- **Finished agents are folded.** In "Related chats" a finished sub-agent moves under "Previous
  agents", with the failed ones counted. One with a chat still at work under it stays above. No row
  moves while the pointer or the keyboard is in the list; a chat that arrives meanwhile waits
  under "Show 1 new".
- **A worker can put a button under a reply.** `host.chat.registerReplyAction` adds one after "Copy
  reply", with the reply's text and the place it is drawn in, such as for reading it aloud.
- **Contrast, chat width and panel animation in Settings, Appearance.** Contrast follows the device
  (more where it asks for more) or is softer, standard or more; the chat's column is comfortable,
  wide or full; panels take 0 to 400 ms to open. Each counts for this device, like the theme, and
  has a reset. Nothing changes until something is chosen.
- **A file opens although the IDE isn't there yet.** The first click offers to add the `ide` worker, or
  to start it when it was stopped, says what comes with it, and opens the file when it is ready.
- **A file link with a short path opens the file it means.** When an agent writes `gate.ts`, or a path
  from its package or the repository's root, and nothing is there in the chat's folder, the one file
  that ends in it is looked for. If several fit, a menu at the link lets you choose.
  The folders the agent worked in before (a command's `cwd`, `cd` and `git -C`) count too, and when
  nothing fits there, those of its sub-agents.
- **The chat's header says where the chat belongs: project / parent / this chat.** The parent is the
  chat a sub-agent or a side chat belongs to, the one it was forked from, or the one whose agent
  started it. A click opens it, and it folds to "…" when there is no room. The project starts a new
  chat in it. The title opens the chat's menu, the same as in the list, with **Conversation
  details** in it; a double-click or F2 renames the chat in place. A chat that a schedule started
  says so behind its title and opens the schedule. The project's chip under the header is gone.
- **One line adds up a chat's sub-agents.** With two or more, "Related chats" starts with
  "5 helpers: 1 needs you, 3 at work, 1 done". It counts folded ones and those further down
  too, and says how many are missing from the list. The header counts how many helpers need
  you, how many are running and how many are done, even in chats this tab has never opened.
- **Saved chats keep up when another chat is open.** When a reply finishes, the console
  updates the copy in this browser. A hidden tab catches up when you return.
- **Search says why it found a chat by its pull request or branch.** With no message to show, the
  palette names it under the title: `acme/shop#12` or `feat/login-fix`. Needs the session-manager
  that finds chats by them.
- **One set of diff settings, for every diff.** Settings has a "Diffs" section: stacked or side by
  side, red and green or blue and orange, and whether changes in spaces, tabs and line ends are
  hidden. The chat, the IDE, the Workers page and worker pages follow it at once. It is kept on
  this device, like the theme. A diff in a narrow place is stacked either way, and so is a new or a
  deleted file.
- **A new chat suggests how iii can help,** from what you really do: a chat that stopped at a usage
  limit and can go on, or a schedule for what you asked by hand on three different days. One
  suggestion at most, last. The words you repeat are kept in this browser only.
- **⌘K finds projects.** Type a project's name or folder; Enter starts a chat in it, in the folder
  used last there. The filter "Projects" shows them alone.
- **A new chat in the project of the open one, or without a project, with one key.** ⌃⌘G (Alt+Shift+G
  on Windows and Linux) or Shift+click on New chat starts one beside the chat that is open, without
  asking; with none open, New chat asks as before. ⌃⇧N (Alt+Shift+N) starts one without a project;
  "or start without a project" in a new chat shows that key.
  Both are in the command palette too.
- **A new chat says which pull requests wait for you.** With the `github` worker: one whose checks
  failed, one with changes asked for, a question to you, a review asked of you. One row for each
  reason, only of the chosen project, and of the one it was forked from once the `ide` worker names
  that too (`remotes` of `shell::scm::repository`). It opens the chat it is linked to, else its page.
- **A new chat says what waits for you.** Under the message box: chats that need an approval or an
  answer, runs and chats that failed, and answers not read yet; then where you left off, the
  project's changed files and chats written but not sent. Four rows at most, each opens with one
  click and can be put away, on every device. "See what iii can do" stays for somebody new.
- **A chat in Claude Code, Codex or another agent takes the name its agent gives it.** The first
  words stay as its title only until then (`title_by: "client"`).
- **Comments on the lines of a pull request, sent as one review.** Choose lines with the pointer or
  the keyboard; they wait until you send them. After a push they stay, say that they were written on
  an earlier commit, and go to the same lines again while those say the same. Answer and resolve
  conversations where they stand, and tick files as viewed, on the service as well.
- **Formulas in replies.** Settings, Appearance has "Math formulas", off until you turn it on for
  this device: `$x^2$`, `$$…$$`, `\(…\)`, `\[…\]` and a `math` block are then drawn as formulas
  in the assistant's replies. Prices such as "$5 and $10", `$HOME` and code stay as they are.
  Copying and quoting give what was written, a screen reader reads the formula, and one that is
  broken or not finished yet shows its text. Approvals, questions, the messages you send and worker
  pages show what was written. While it is off nothing of it is loaded.
- **Answer a private form in the chat.** See who gets the value, fill in the form or put it
  off, and see what the agent heard. If the form changed, review it before saving.
- **A new message box to try: Settings › Chat › "Rich text composer".** It shows headings, lists,
  bold and code as you write, instead of their Markdown. It's off by default and set per browser. Both
  boxes keep the same draft, so an unsent message and its files stay when you switch. If it can't be
  loaded, the usual one takes over and says so. A build starts everybody on it with
  `VITE_ADE_COMPOSER=rich`; a choice made in Settings wins.
- Drag a tab into another pane or to an edge to split it off. Drop above or below to stack
  panes and drag the divider to change their heights. The tab menu also works on touch screens.
- **A chat an agent started names the chat it came from.** "Started by Fix login bug", where it
  begins: the name is that chat's title of now, and opens it.
- **The code of a pull request comes back where you left it**: all commits together and each one
  alone have a line of their own, also after another pull request was open.
- **Choose whether a message joins the running turn or waits for its end.** Settings › Chat ›
  Follow-up behavior: Steer (the default, as before) or Queue, per browser. Mod+Enter does the
  opposite for one message (Mod+Shift+Enter if you send with Mod+Enter). A waiting message has
  **Send now**, which sends that one alone, also into the running turn, and leaves the others as
  they are. When the agent doesn't say whether it took it, the message stays in the list and says so.
  Needs a harness with `harness::send_queued`.
- **A message from another chat's agent reads as a message,** with the chat it came from
  (`harness::tell`). Where iii can't prove who sent it, the line says "Says it is from".
- **You see which schedule, workflow or worker sent a message.** A grey line names the
  sender and shows what the message is about. Open it to read the prompt or go to the
  schedule. A sender this console can't read is named "Unknown sender".
- **A comment asks who reads it, where that matters.** On a request of a service desk you choose
  between an internal note and a reply to the customer, and the button says which one it sends.
- **The effort one step up or down with a key.** `Ctrl+Shift+.` goes one level up and
  `Ctrl+Shift+,` one down, with Control on a Mac too. `⌘⇧/` still goes round in one direction.
- **Files can start collapsed** in the Code tab of a pull request: "Default diff file state" in
  Settings, with the other diff settings.
- **Regenerate title.** In a chat's menu in the list, and in Conversation details: a small model
  reads the whole chat and writes its name again. It keeps the name when that still fits, and says
  so. While a name is being written, the first one of a new chat included, a light runs over it in
  every open window. Needs a harness with `harness::regenerate-title`.
- **A sub-agent's row says which harness runs it.** The harness's logo carries the state as a dot.
- **"Steer" above a message shows that it joined the running turn.** A message that started a
  turn has no mark. In iii's own chats, too, and there also while it still waits in the queue.
- **"Add project" always shows every source.** GitHub and GitLab are listed without their worker
  too, and before anybody has signed in: `owner/name` (on GitLab also `group/subgroup/name`) is then
  cloned from github.com or gitlab.com with the computer's own Git sign-in. "Connect" opens the
  service's setup, or "Add worker" on the Workers page when the registry has a worker that isn't
  here. What an older harness or IDE worker can't do is shown, disabled, with what it needs. Another
  part of the console can open the page at one source:
  `requestPaletteOpen({ page: 'add-project', source: 'github' })`.
- **"Add project" is a page of the command palette.** It makes a project from a name, a folder on
  the engine's computer, a Git address, or a repository of yours at a connected service. The
  sidebar, ⌘O, the palette, a new chat's list of projects, Settings and the page without projects
  all lead there. The form "New project" is gone; "Edit project" still sets the colour, more
  folders and accounts. While a repository is being cloned, a banner above its chat's composer
  shows the progress, also after a reload. What you write there stays, and you can send it once the
  clone is done. "Cancel" stops it; after that, or when it failed, "Retry" clones again and "Remove
  project" takes the project out of the list. "Local folder" works with every harness that has
  projects. Nothing asks where a clone or a new project goes: that is Settings › Chat › "Folder for
  projects", empty for the home folder, and when the name is taken the next free number follows. The
  other rows need newer workers: a new project `harness::projects::create-new` and
  the `ide` worker's `shell::repository::create`, cloning `harness::projects::clone` and the `ide`
  worker's `shell::repository::clone`.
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
- **A draft you wrote in another browser is there when you open its chat,** come back to the window,
  or type after a pause. Until now the composer stayed as it was when the page was loaded, and the
  next key saved that over the newer text.
- **The chat list is there at once after a reload.** The browser keeps the list from the last visit
  and the sidebar shows it, marked "saved 5m", until the engine has answered. A chat can be opened
  from it, nothing else. Titles, folders and times are kept, never an unsent draft.
  Keys and passwords with a known shape are masked in the titles.
  Another project on the same address never shows it; one ADE folder whose engine address leads
  to another engine counts as the same project until that engine answers. Settings › General ›
  "Last chats while connecting" turns it off and deletes it. If the browser cannot save
  the change, the switch stays on and says so.
- **The click that installs Voice again starts the dictation** also in a browser that remembers
  dictation as switched off: it waits for a microphone that can start.
- **The artifacts of a pull request** have a tab beside its code: who attached what, how many commits
  came since, and the text of a report. It is there where the service has some.
- **A chat that only reads says so.** An investigation of Sentinel's is held to the functions it
  was opened with, whatever is typed in it. The line above its composer says "This chat only reads.
  Open a new chat to change things." (session metadata `held_to_reads`, the
  chat's own id, so a fork doesn't say it).
- **Pull requests and issues open beside the chat**, from a link in a reply and from the side panel,
  where a connected service has them. Cmd or Ctrl and a click opens the website; "Open pull requests
  and issues here" in Settings turns it off.
- **`/clear` starts a fresh session in the same chat.** After it a line above the composer says that
  your next message starts one; its X keeps the current session. Then "New session" stands in the
  chat: everything above it stays on screen, and the agent sees none of it. During a reply `/clear`
  waits in the queue as a row of its own, in front of that message. Files and skills you attach go
  with the message, and a handover to a new chat tells only what is below the line.
  It needs a harness worker with `capabilities.clear`; with an older one the menu says so, and a
  typed `/clear` is never passed on to the agent.
- **Agent credits are removed when you merge in the console.** "Co-authored-by: Claude" and
  "Generated with …" no longer end up in merge and squash messages; people stay as co-authors. The page of a pull request shows the
  message before you merge. On by default, in Settings under "Repositories", or per project.
- **Drag a chat from the chat list into a message.** Dropped anywhere on another chat, it becomes the
  same `@session` chip the `@` menu makes, where the caret is. Pinned chats and a project's chats
  are still rearranged by dragging them within the list.
- **From a pull request or an issue into a chat.** "Start a chat about this" opens a new chat with its
  address, and "Watch this for me" one that is told what happens to it. Nothing is sent before you
  send it.
- **How long a sub-agent took.** Its row and its card count while its turn runs and then show how
  long that turn took. Needs a harness that sends the turn's times; without them the row says the
  state.
- **Start in background.** Cmd+Enter (Ctrl+Enter elsewhere) in a new chat sends the message and opens
  the next new chat at once, with the same project, model and agent. Cmd+Alt+Enter does it
  too, also where Cmd+Enter is the send key and in a chat that has started. On a phone it stands in
  the composer's menu. The chat is in the sidebar from the first moment, and a line says when it has
  started, with Open. One that could not start says why and keeps the message and its files as its
  draft.
- **Send and go to the next chat.** Cmd+Enter (Ctrl+Enter elsewhere) in a chat that has started sends
  the message and opens the chat below it in the list; after the last one a new chat opens. With
  Cmd+Enter as the send key it is Cmd+Shift+Enter. Until now Cmd+Enter only sent. It still only
  sends, and stays, while the chat works, has queued messages or sub-agents at work, or waits on an
  observer, and with a message you began during a turn.
- **A reload no longer loses a new chat's first message.** While the chat was starting, its files
  uploaded or the harness had not answered yet, the message was only on the page. It is now kept
  with its files, and is back in the composer after the reload unless the harness has it already.
- **New chat in this folder.** The menu of the folder row in a chat's side panel opens a new, unsent
  chat that works in the same folder, also when that is a worktree. It gets no worktree of its own.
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
- **A chat's whole family in one list.** The Context panel's "Related chats" takes the place of
  Sidechats and Agents: the parent on top, then forks (never shown before), sub-agents and side
  chats, newest first, each with its own children under it. A fork's or a side chat's source counts
  as its parent, and one that was deleted says so. Titles follow a rename. The Context tab counts
  the same chats, nested ones too. On a phone one "Chats" chip shows them. Gone from the rows: a
  side chat's message count (a screen reader still hears it), "10m ago", and the icon and colour an
  agent picked for itself, which its chip above the composer keeps. Hid Agents but not Sidechats? The section shows again, once.
- **A new chat can get a git worktree of its own.** Settings › Chat › "New chats in their own
  worktree" (off by default), or a project's own choice in its dialog. The first message makes the
  worktree beside the repository, on a new branch from the newest commit of the default branch, and
  the chat works there, in the same subfolder. A line in the chat names the folder and the branch,
  and says when the remote could not be reached or local commits stayed out. The message shows at
  once, with "preparing worktree"; Stop ends the wait and gives it back. If making the worktree
  fails, nothing is sent and the text goes back into the composer. A folder that can have none is
  used as it is, and the chat says why. The worktree does not become the next chat's folder, and the
  chat stays in its project. When the worktree is gone, the chat says so and waits for another
  folder. Needs a harness whose chat settings have `worktrees` and an IDE worker with
  `shell::worktree::create`.
- **A new chat's worktree is made while you write.** Two seconds after the first letter the console
  begins with it, so in most cases it is ready when you send. Pick another folder, delete the chat or
  leave it unsent for ten minutes, and it is removed again. Needs an IDE worker with
  `shell::worktree::remove`.
- **The folder picker works with the arrow keys.** They walk from the search field through the
  folders and back, and Enter takes the first match.
- **A chat you wrote but never sent stays in the list.** It leads the list in yellow, with its first
  words, and survives a reload with its text, files and settings. New chat always gives a fresh one.
  The X on its row discards it, with five seconds to undo.
- **A chat with something unsent in its composer says so in the list,** with a pen and a light
  yellow tint. The open chat isn't marked.
- **A sub-agent's chat says where to write.** Under a sub-agent's chat that nobody can write to,
  "This is a sub-agent's chat. Write to Fix login." names the chat that started it, as it is
  called now, and opens it. Any other read-only chat still says "This conversation is read-only."
- **Shortcuts on the installed console's icon.** Hold the icon on an Android phone, or right-click it on
  a computer: "New chat" starts one, as New chat in the list does, and "Find a chat" opens the search
  over the chats. An app that is installed already gets them once the browser looks at its manifest again,
  within a day or so.
- **A chat at its usage limit says so on the message box, with what you can do.** "Usage limit reached. Carries
  on at 23:00" with "Don't wait" and "Try now", or "Back at 23:00" with "Carry on at 23:00" where it
  doesn't go on by itself. The card of the failure asks for nothing while the chat waits, once the
  limit is back, or after the chat has tried again. For a Claude Code account the card above the
  composer keeps to the other accounts, and the time stands in one place. "Carry on after a usage
  limit" in Settings › Chat turns waiting on or off; it is off at first. Needs a harness with
  `harness::usage-limits::list`.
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
- **Which look of a part is drawn is one entry in `configuration`,** so every device follows. The
  first is `console-model-picker`: `ade:NAME` for one of the console's own looks, `null` while
  none was chosen.
- **A reload no longer loses what you were sending or changing.** A message whose files still
  upload comes back into the message box, files and all, when the page goes away before it
  was sent. One that did arrive is not offered again, and when nobody can tell, the chat says
  so. The unsaved words of an edit in the queue open again at their message.
- **Keep a key out of the chat.** A recognized API key pasted on its own line becomes a chip
  above the draft. Pick `/secret` for other values. Only the name goes in the message.
  Choose **Use in the form** to fill a private form from iii’s agent. You still press **Save**.
- **A message sent while another agent works says whether the agent has read it.**
  Agents read such a message between two steps. Until then it says "waiting to be read";
  when the turn ends first, that it may not have arrived. Claude Code confirms what it
  read; on a message to an agent that can't tell, it only says that it joined the turn.
- **`#123`, `@name` and a commit are links** in what people write on a pull request or an issue, as
  on GitHub's and GitLab's own pages.
- **The code of a pull request without its tests.** "Hide test files" in the Code tab leaves out
  tests, mocks and fixtures and says how many; one with an open conversation stays. The files come in
  the order of a review: source, then tests, then lock files and what else is generated.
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
- **`/side` and `/model`.** `/side why is it red?` opens a new side chat, asks there and shows it,
  while this chat goes on, also in the middle of a reply; files go along, and `/btw` does the same.
  `/model` opens the model picker, also behind other words, and leaves the draft alone. Where one
  can't run, the menu shows it greyed with the reason; typed anyway, it says the reason and your
  words stay in the composer. `/side` works in a chat that iii runs itself, and in one of another
  agent whose harness allows side chats, such as Claude Code's; an agent that has a `/side` or
  `/btw` of its own keeps it. `/model` takes the place of an agent's own, such
  as Claude Code's, which the console doesn't follow; an agent that chooses its model itself keeps its
  own.
- **Hand a chat over with the next message.** Pick another agent and its model in the composer.
  The pending line names both agents and models, says what goes along and lets you undo the pick.
  When the new agent may ask less before acting, the chat waits for you to agree. The pick and
  the question follow the chat across windows.
- **Edit a queued message while you are writing another.** Its Edit works with words or files in the
  message box: they are set aside, and come back whole once you save the message, press Cancel on
  its row, or it has already gone. The row stays in the list meanwhile. ↑ still opens the newest one
  from an empty box only. With a harness that has `harness::hold_queued` the message also stays in
  the queue, at its place: reload the page in the middle of it, and the message is there, paused.
  Open in two tabs, it waits for both. Its files stand where they stood in the words, and one that
  has to be sent anew, for a file or a mention, goes back to its place.
- **What waits runs on the model you picked since.** Pick another model, effort or speed, and the
  messages that wait for a turn of their own take it too, paused or not; Resume and Send now come after
  that. While such a message waits, the model can be changed also while the agent works. Each says under
  it what it runs on ("Opus 5.6 · High"); one that joins the running turn says nothing. Needs a
  harness with `harness::repick_queued`; with an older one a message keeps the model it was sent with.
- **Queued messages stand at the end of the chat.** Each looks like the message it will be, dashed
  until it is sent, and can be read in full; before they were one-line rows above the message box.
  Of a longer queue the first two show, and "Show all" the rest. Drag one by its grip or move it with
  the arrows beside it. Mod+Shift+Enter sends the first one now, and so does Ctrl+Enter while the
  message box is empty; Alt+↑ with the caret at the start opens the latest for editing, and all
  are in the shortcut list. Scrolled up, the way back to the latest message says how many
  wait.
- **The empty composer suggests what you might write next.** After a reply it stands there in grey:
  Tab or → takes it as text, on a phone a space or a tap on the hint, Escape or typing is rid of it,
  and nothing is sent for you. On by default with a harness that has `harness::next-prompt`; Settings › Chat turns
  it off.
- **The effort beside the model as bars.** Choose "Effort display" in General settings: the level's
  name, as before, or bars that rise from the model's lowest level and are filled up to the chosen
  one. The tooltip with a mouse and the button's name for screen readers still say the level.
  Default has no bars. Max and Ultra keep their names, so Extra High fills all bars even where
  the model has Max above it. Off is all bars faint. A model with fewer than two levels that get a
  bar, or with more than seven levels, not counting those that always stay a word, keeps the names.
- **A repository on GitHub can be cloned with the account that is signed in in the `github` worker**,
  also a private one. "Use your GitHub account" on the page where the folder is chosen is on until
  somebody turns it off, and this browser remembers it. When the account can't be used, the page says
  so before there is a project. Later fetches use this computer's Git sign-in. Needs an `ide` with
  `shell::repository::clone-with-account`.
- **Undo in the chat list.** Pinning, unpinning and archiving a chat or a project can be taken back
  for five seconds, with Undo at the end of the list or Cmd+Z (Ctrl+Z).
- **You say which workers' pages the ADE loads.** Started with `--allowed-ui-workers state,kanban@1.4.0`
  (or `III_CONSOLE_ALLOWED_UI_WORKERS`), it loads only what these workers add, and its own pages. The
  list holds until the next start, and the settings show it. Without it nothing changes.
- **A worker can ask a chat to stay where it is.** `iii:stop-following` on the message list stops it
  from going back to its end, for a worker that shows a place further up, as reading aloud does.
- **The pull requests and issues pages hear of changes instead of asking.** A worker that watches its
  service says so, and the pages have no timer for it: a comment, a check or a merge shows by itself.
  Nobody looks while you are in another tab; coming back shows what you missed.
- **A pull request's row shows its branch**, and its repository unless only one is chosen. In a
  search, one with a word in the title and another in its branch or author comes before what was only
  found in the text.
- **A switch for ACP version 2 with Codex** in the acp-client settings form (`protocol_v2`, on by
  default): off makes the built-in Codex speak version 1, as every other agent does.
- **Why a check failed, beside the pull request.** "Log" opens the end of what it printed, with its
  errors in red, and "Run again" runs this check alone, after a click that names it. The checks are
  unfolded when one needs somebody. Where a service offers neither, the link stays.
- Newest or oldest comment first: what you choose on one pull request or issue holds for all.
- **A long review shows what is left.** "Hide viewed files" in the Code tab of a pull request leaves
  out what you ticked, until a push changes it. A file you tick stays until you open the pull request again.
- **Look at a related chat without opening it.** Hover or keyboard focus shows its title, model,
  effort and speed, its state, its branch or folder if it is another one, and the last thing it
  said, read only then. "Details" in the row's menu shows the same on a touch screen.
- **Queued messages wait for you after a restart or a Stop.** They stay in the queue, in their
  order, marked Paused, and go out with Resume or your next message. With a harness that cannot
  hold them, a restart sends them and a Stop puts them back into the composer, as before.
- **A star on every model.** A click on it puts the model among the starred ones, or takes it out.
  There is no limit of five any more. A star belongs to the harness it was starred in; the ones you
  already have stay, and are shared by every harness that offers the model.
- **A text in the box, written for you.** Under each box of a pull request or an issue: Generate, then
  Shorter, Try again and Undo. The model you chose for writing gets what the page shows and your own
  words, and the row says before you press where they go: to which model, where the router tells.
  Nothing is sent by itself, and without `llm-router`'s
  `router::draft` there is no row.
- **You see which chat sent a message.** One that another chat sent into this chat is folded to
  one line with that chat's name and its first words, so your own messages stand out. The name opens
  the chat, and says its title as it is now. Click the line to read the message in place;
  find in page and "Show in conversation" reach a folded one too. A chat that wrote to itself says
  so. The Markdown export and the handoff summary name such a message as another chat's, not as
  yours. It needs a harness and a session-manager that record the sender (`sender` on the entry);
  older messages look as before.
- **A diff says what it leaves out.** Hidden whitespace, with a button to show it; that only the line
  ends changed. A screen reader hears "Added" and "Removed" with each changed line.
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

- An empty line in a code block is drawn again; the lines around it stood together.
- A link in a reply that leads nowhere (`[Note](obsidian://…)`, `[Note]()`) is text. It looked like
  a link, and a click opened the console a second time in a new tab.
- A footnote's number in a reply leads to the note and back again, and a link to
  a heading leads to the heading. Each of them opened a second console in a new
  tab.
- **Importing a Claude Code session that was compacted brings all of it.** The preview, the number of
  messages and a plain import had only what came after the last compaction, and a session compacted
  at its very end was refused with "No supported Claude Code messages found".
- **Hide whitespace changes the diff that is open.** It kept showing the old one until it was
  opened again.
- **A copy that fails says so.** When the browser didn't allow it, most copy buttons did nothing, and
  pasting gave what had been copied before. A message in the corner says it now. A screen reader
  hears a copy that worked, also one from a menu. Claude's sign-in and the traces said "copied"
  either way; the traces' buttons say it only when it's true now.
- **One broken line no longer hides a history from the import.** A Codex or Claude Code history with
  a line cut in the middle of a write was left out of the list and refused with "Invalid history at
  line N". The line is left out now, and the preview says so. The same goes for a Claude Code history
  in which a message follows one that is not in the file.
- **The import says why it leaves a history out.** The count under the list names the reasons, and
  the search finds a history by its id. Continuing in an agent whose worker cannot do it says to check
  that the worker is running and up to date, instead of "Function not found".
- **A click in the chat list opens the chat you aimed at.** Sorted by activity, a row could move away
  just before the click, which then opened its neighbor. The order now waits while the pointer moves in
  the list or the keyboard walks through it.
- **The engine's address is shown without its credentials, query and fragment** in the ADE's own log
  lines, in `ade::status` and in `/runtime`, which the engine indicator shows. The ADE still connects
  with the whole address. An address that can't be read, or has an `@` after its host, is shown as
  "unparseable url". The ADE's log no longer has the SDK's "iii connected" line, the debug lines of
  its telemetry connection or the trace lines of the WebSocket handshake, which repeat the address;
  the ADE's lines at the start name the engine.
- **The mouse wheel works with the pointer on an open tooltip.** The tooltip took it, and the list under
  it stood still until the pointer moved away. The first turn closes the tooltip now, and the list
  scrolls on. The same goes for the tooltips in Traces and for a picture's preview in a message.
- **An Enter right after a reply is no longer ignored.** After each turn the chat looks whether its
  folder is still there, and cannot send meanwhile: 50 ms, or a second on a busy machine. An Enter in
  that time, or a click on Send, did nothing and the message stayed in the box. It now goes as soon as
  it can, as it does while a chat is still loading. It stays in the box if the folder is gone or
  another one by then, or after a Stop.
- **What a page of the console observes goes to that page alone.** The functions a page registers
  for its own updates, such as the output of a terminal, a file watch or a chat, can no longer be
  observed by another worker, a script or an agent (`NOT_OBSERVABLE`). The page receives them as
  before. The ADE sees to it for every page, on this computer's engine and on a saved one. A saved
  engine needs iii 0.26 or later: an older one does not register these functions, so the page's
  updates do not arrive there.
- **The auto-mode allowlist in Settings lists only functions allowed whatever their arguments.** An
  approval rule with argument limits stays a rule: it isn't ticked there or added to new chats as
  trust, and saving the default mode or the allowlist leaves it as it was written.
- **The browser no longer translates the console.** Chrome and Edge put elements of their own where a
  page's texts were. The console then went white on the next change, for example when a turn ended.
  It now asks them not to translate it. An agent still answers in the language you write in.
- **A question for your approval stands at its own call.** A call that was approved on another device
  asked again when the chat was opened. When a model used a call's id again, or a
  sub-agent's call had the same one, the question could stand at the wrong call or not show at all.
- **Enter sends a pasted text that ends in `/word`, `@word` or `#word`.** It opened the menu, and Enter
  put its first entry into the text instead. The same for a waiting message taken back to edit. The
  menu opens once you write on.
- **The console rests when nothing happens.** The dots beside a working chat and the ring of a "live"
  dot kept the browser repainting the page for as long as they were on it, which made every click and
  pointer move slower. They look the same and no longer do. A failed chat's red cross stands still.
  The live timeline in Traces moves when it has a pixel to move, not for every frame.
  The chat list measures where its rows are only while rows move.
  Behind Settings, which covers the window, nothing is drawn any more, so the chat behind it no longer
  shows through for a moment when the theme changes.
- **A call that waits for your approval shows the function and the request that will run.** The card
  writes the function id under the title, also when it is collapsed, and marks the agent's description
  with "Agent says:". The function and the request are the approval gate's: where they differ from what
  the agent wrote, the card shows what the gate holds and says that long values may be cut and secrets
  masked. The end of a cut value comes from the transcript only when it stands in the same place there.
  What the agent wrote is a click away, under that name. "Show raw" has the whole request behind a
  preview, also the folder scope the harness adds and the values a worker's own card hides, long lines
  wrap, a JSON text stays as it is sent, and a preview that draws nothing gives way to the request. A
  line above the buttons says which function "approve always" allows, and in which chat.
- A call whose arguments the agent wrote beside `function` shows them. The card said the request was
  empty.
- "Approve always" on a sub-agent's call is stored in the sub-agent's chat, so it stops asking there.
  It was stored in the open chat. In any chat, the rule is stored once the approved call is over. If it
  can't be stored, the chat says so: the call was approved, and the function asks again.
- **What a page sends no longer overtakes a message whose files still upload.** Both waited until
  the chat could send, and then went at the same moment.
- **A chat that finishes while you are elsewhere no longer misses its mark.** With another change on
  the way at the same moment the list overlooked it, and the chat looked as if its reply had been read.
- **An answer to an approval is for the request on the card.** The console sends which request it
  shows, so an answer that comes late, when the call was answered elsewhere or waits for something
  else by then, changes nothing. The card says so, and "approve always" then stores no rule. An open
  confirmation closes when another request takes its place.
- **A file under a reply says “may have changed”** when the only edits were cut short. Line
  counts include only confirmed edits, leaving out refusals and failed parts of a batch.
- The approve, deny and always commands answer the row of the chat you last clicked or focused, also
  when it is in a group of calls. While that row waits for no answer, because it is a message, a
  group's header or an answered call, they are off: click or focus the waiting call first. When you
  used no row yet, they answer the only waiting call.
- **On a phone, an address opens its page in front.** `#/workers` opened the page beside the chat and
  left the chat on screen. A page an agent opens beside the chat still leaves the chat on screen.
- **An open hint no longer uses up the Escape.** With the mouse on a button whose tooltip showed, the
  first Escape only closed the tooltip, and the agent went on until the second. It now closes the
  tooltip and does what Escape does there. So do a picture's previews, in the message box and in a
  reply.
- "Next message" and "Previous message" reach every call of a group. They stopped at its first one.
  "Expand or collapse" and "Copy" act on the call in focus, not on the first of its group.
- **A reply no longer loads a picture from another site by itself.** `![x](https://…)` in any text the
  ADE draws as Markdown (a reply, a tool's result, a diagnosis, a Markdown file's preview, a worker's
  page) became an `<img>`, so an agent talked into writing one sent whatever the address spelled out
  to that site. The picture is now the file chip with its host beside it and, once the reply is
  written, a "Show picture" button; nothing is asked of the host before the tap, on hover neither, and
  the tap loads that picture only.
  A picture of the ADE's own origin, `data:` and `blob:` show as before. The address decides, as the
  browser reads it: `//host`, `https:/host`, `name@host` and another port are other origins. A signed
  storage link is one too.
- **A disabled switch, checkbox or radio button looks disabled.** It was dimmed only by a style that never
  applied to it, so it looked like one that can be used.
- **A chat let go right after it was dragged stays where it was dropped.** Without a last move of the
  pointer it went back to its old place.
- **"Action required" lands on its card.** Pressed right after scrolling, it could stop with the card
  outside of the view.
- **A jump far back in a long chat costs less.** Finding old text or following a link to an old
  message loads everything in between. Putting 1,000 turns together took 11 seconds of computing,
  and takes a tenth of one now.
- **Many rows at once no longer leave the chat empty for a moment.** After a reconnect, or in a tab
  that was away, a chat that follows its end showed a frame or more without any row.
- **A Mermaid diagram no longer loads anything from another site.** A node's `img`, an actor's `icon`
  and `url()` in a style or in `themeCSS` were fetched while the diagram was drawn, though the
  finished one never shows them. Mermaid now draws in a document of its own, whose policy lets only
  its script and `data:` through; a diagram with a remote `img` shows its source instead.
- **A file in the home folder opens from a chat.** `~/.claude/CLAUDE.md` in a reply was looked for
  inside the chat's folder. It now opens from the home folder of the machine the IDE runs on. Needs
  the `ide` of this version.
- **No "1 more" that hides a single chat.** Under a project a fourth chat stood behind a line as tall as
  itself. It shows now; from the fifth on it is "2 more".
- **The message field takes the cursor when something asks for it, also on a phone.** In a chat nobody
  had written in yet it stayed out with touch. New chat itself leaves a phone's keyboard down, as
  opening a chat does.
- The ADE's pages tell the browser not to look up the hosts of their links at rest
  (`X-DNS-Prefetch-Control: off`); Firefox still does on hover.
- **Light and dark change in one frame.** Buttons, fields, chosen rows and an open menu kept the old
  colours and faded for a moment on a page that had changed already. The same for the contrast, and
  when the device changes by itself.
- **A file you take out of a draft and bring back with an undo arrives.** Taking it out had deleted
  its stored copy, and the message then pointed at a file that was gone. It is stored again now.
- **A finished call keeps its row when a later one has the same id.** Some models use the ids of an
  earlier turn again. The later call then took the earlier one's row away and showed its result.
- **The times of a Traces tab no longer show through the tab in front of it.**
- One Mermaid diagram with a theme colour Mermaid can't read no longer makes every later diagram show
  its source until a reload.
- **An undo no longer brings another message into the box.** After a send or ↑ and ↓ through the
  waiting messages it put the sent or waiting one back, ready to be sent a second time. What is put
  into the box right behind a send is no longer lost either, and a draft that is only a file stays
  where it is when you press ↑.
- **A sent message no longer comes back as a draft.** Sent while its draft was still being saved, or
  after a save whose answer got lost, a message stayed in the session as an unsent draft and was
  back in the composer after a reload.
- **A text button is readable in the dark theme.** "Retry" on a function call that
  didn't load and "Try again" in the cloud panel were in the blue of a filled button, too dark to read
  there. They have the accent's text colour now, as a glyph or an id has. The light theme stays as it was.
- **The composer's harness picker no longer draws over the buttons beside it.** In a narrow chat
  pane the group of controls on the left shrank under its own buttons, and the harness picker
  and the model sat on top of them. That group now keeps the width of its buttons, the harness
  picker folds to its mark in a narrow row as the other pickers do, and the model's name is what
  gives way.
- **A model that has only an id shows its version with a dot.** `claude-sonnet-5-6` from a provider
  that gives no name read "Sonnet 5 6"; it is "Sonnet 5.6" now. A date or a size in an id stays as
  it was.
- The sign-in window of an ACP agent says that the agent's own command can close by itself once the
  agent is signed in, and to quit the command if it stays open after that. With acp-client's change that stops
  such a command, a person no longer has to quit one that stays open, as pi's terminal does after
  `/login`; an older acp-client, or a command whose screen does not change, still needs it.
- **A chat picked in the palette opens in the workspace the palette switches to**, and so does "New
  chat". A chat page there went back to the chat it had shown last. "New chat" also stays while a
  chat picked before is still being read.
- **Keep on a question's side chat writes only its own mark.** It wrote the side chat's whole
  metadata back, so anything another writer stored in that moment was lost.
- A message with only a picture or a file is sent without an empty text block, which made
  Anthropic refuse every later turn of the conversation.
- **A message sent before the permission mode has loaded waits for it.** The composer names no mode
  until it knows it; it showed "Manual" until the mode was read, and also when it could not be. A
  message also waits for a mode you just picked, and the last one picked is the one that holds. When
  the mode can't be read or set, or the gate doesn't answer within 10 seconds, nothing is sent, the
  text goes back into the composer and the chat says why; the next message asks again. Without the
  approval gate nothing changes.
- The context pane names a sub-agent once when its title is its display name.
- **A reload opens the chat again that was open.** The chat pane came up with an empty new chat
  instead.
- **Saving a worker's settings keeps what changed elsewhere.** The form wrote back the whole entry
  as it was when it opened, so a value an agent, a terminal or another device had changed since was
  put back without a word. Save now reads the entry again and writes only what was edited in the
  form. A setting changed on both sides shows both values, and nothing is written until one is
  chosen. If another save lands in the very same moment and yours replaces it, the save bar says
  what was replaced. In Settings an open form also takes in such a change at once, and keeps the
  edits in it. The provider settings beside the model picker save the same way.
- **Older messages that load above no longer move what you read** when the first reply hands its
  agent's name to an older one.
- In a conversation opened again, the row of an ACP agent's tool call or sub-agent has its name
  while its result is not fetched yet. It showed the function id and the raw arguments until it was
  opened. A row whose arguments are not fetched either still shows the function id.
- **A message you just sent keeps its bubble.** It could lose its background until a reload if its
  movement was cut off right at the start.
- A sub-agent renamed after it started, by itself or by you, shows its new title in the chips
  above the composer, on its card and on its task. They kept the name it was spawned with.
- **Long paths and reasons are no longer cut off in the cards of tool calls.** They break onto the next
  line, and so do long response headers. The keyboard shortcuts and the prompt for product updates
  keep their buttons in reach on a small screen: only the text between them scrolls.
- **A side chat whose sub-agent still works says that it waits.**
- **A double click on Send no longer stops the agent it has just started.** Stop takes Send's place
  as soon as the message is out, and got the second click. For half a second after a click on Send it
  now ignores the mouse; a key always stops.
- **What you type after a click on a file's chip goes behind the chip.** The click selects the chip, and
  each letter then landed at the very front of the message, so "please" read "esaelp". The same for a
  function and a command you had mentioned.
- **No empty space above a reply that was fed no memory.** The memory worker notes the bank also when
  it recalled nothing, and the reply got a header line with nothing in it.
- **The composer's `@` menu finds names with spaces.** It closed at the first space, so `@Fix login`
  could not find a chat, a ticket or a file by its whole name. It now stays open as long as a found
  name contains what was typed; in ordinary prose it closes and Enter sends, as before. A time in a name,
  as in `@Standup 10:30`, doesn't close it.
- **One Escape does one thing.** With text marked in a running chat, Escape hid the Copy and Ask in
  side chat bar and stopped the agent too. Now it only hides the bar, and the next one stops the
  agent. Escape while a tab is dragged only ends the drag, and in Safari the Escape that ends an input
  method's composition no longer stops the agent.
- **The setup wizard no longer blames the key when listing the provider's models fails.** A provider
  rejects a key by answering with no models; when its `refresh_models` fails instead
  (`provider/upstream_unavailable`), the Connect a model step said "returned no models for this key"
  all the same, and sent the person to paste a key that was fine. With no HTTP answer
  (`models fetch failed: …`: no network, a proxy, TLS) it now says "Could not reach <provider> to list
  its models: <the provider's error>" and to check the machine's connection; when the API answered with
  an error (`models fetch http 429 …`), "<provider> did not list its models: <the error>" and to try
  again in a moment.
- **The clean-up of answered side chats no longer lists every chat.** On opening and after each
  break in the connection it read all sessions, a page at a time, to find the few it looks after.
  It asks for those alone.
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
- **A file that changed in nearly every line no longer freezes the console.** Its diff compared each
  old line with each new one: 3,000 re-indented lines took two seconds, 6,000 ten, 20,000 minutes,
  with the whole page standing still, in the chat, the IDE and every worker page. After 1,000 edits
  only the lines both sides have are compared, which is quick and gives as good a diff. What still
  needs more than 3,000, like a long file sorted anew, is shown as removed, then added.
  Above some 6,000 changed lines, or 25 of 1,000 characters each, the changed words aren't marked.
  A line above the diff says so. In a file with many long lines those have no code colours. A file
  that is this slow to compare is edited above its diff instead of in it.
- **A pinned chat stays in the list, however old it is.** Pinned was built from the sessions the list
  had read, so a pinned chat left it once 200 newer ones were there.
- **A diff pasted into the message box is sent as it was pasted.** Its `+ ` lines were read as a
  list and written back as `- `, so the agent got added lines as removed ones, and other lines lost
  some of their indent. A list with a `+ ` line in it stays text now, too, sent as written.
- **Your chats stay in the list beside many workflow runs.** Runs of automations took the newest 200
  places also while the Type filter hid them. The two are read apart now, and "Load more" goes on in both.
- **A draft that is only a file stays when you press ↑ or Edit a queued message.** Without words
  it counted as empty, and the queued message took its place.
- **Search finds a chat however old it is.** The palette asked session-manager, which reads every
  conversation, and then dropped each answer that was not among the 200 sessions the sidebar had
  loaded: "No results" for a chat that is there. An older chat now shows with its matched line and
  opens like any other, among the best 100 matches (30 before). Conversations archived with
  `session::archive` and side chats stay out, as before. A search also no longer starts over with
  every token another chat streams.
- **Running times are right on a device whose clock is off.** How long a thought took and how long a
  sub-agent has been running were counted from the host's start time to the device's own clock, so on a
  phone three minutes ahead both were three minutes too long. The console now learns the host's clock
  from the events that arrive anyway.
- A call, a thought or a batch of calls that you opened in a chat is still open
  when you come back from another chat. One you closed stays closed.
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
- **A folder dropped on a chat says that it can't be attached.** It became a chip like a file's, but
  its content couldn't be read. Files dropped with it are attached as before.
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
- **An attached file stays one block in the message.** A file whose text holds the console's own
  `attached-file` tag, iii's source code for example, reaches the agent whole. The tag is written with a
  backslash there (`<\/attached-file>`), and a `<` in a file's name no longer reads as a tag. The chip
  and the stored original are as before.
- A worker's page comes back when another worker that served the same file is gone.
