# Try it: our open pull requests, all together

**As of 29 December 2026:** this branch is iii's `main` of that day with **878 of our pull requests at iii-hq/workers** in it, so you can start iii once and see them work together. A few are left out. [The list](try/PULL-REQUESTS.md) names each one with the commit it stands at.

**It's for trying only.** iii has not reviewed or merged it, and nobody should merge this branch: the pull requests go in one by one, as always. Use no real accounts and no real data in it.

## Start it

Get this branch first. It's enough to have its newest state:

```bash
git clone --depth 1 --branch joined-check https://github.com/JustYannicc/workers.git iii-try
cd iii-try
```

**In a container (recommended).** An agent with a shell can do whatever the person can do who started it. In a container that's only the container.

```bash
docker build -t iii-try -f try/Dockerfile .
docker run --rm -it -p 127.0.0.1:18113:18113 -v iii-try:/iii/.try iii-try
```

**Ctrl+C** stops it, and the same `docker run` starts it again with your chats. To delete everything: `docker volume rm iii-try` and `docker rmi iii-try`. About 1 GB of Docker's build cache stays; `docker builder prune` clears it, but that of your other projects too. For another port change the first number, for example `127.0.0.1:18200:18113`.

**Or directly on your computer**, with [Node 22](https://nodejs.org), [rustup](https://rustup.rs) and git installed. On Linux it has to be one with glibc 2.38 or newer, such as Ubuntu 24.04 or Debian 13; on an older one, take the container. We have tried it on Linux, not on a Mac.

```bash
try/start.sh
```

It gives you the prompt back once iii is ready, and iii goes on in the background until you stop it.

Then open **http://127.0.0.1:18113**.

The first start builds the console and its workers from source. That is the long part: about 10 to 15 minutes on a machine with 4 cores, and a good connection. After that a start takes a few seconds. It takes about 15 GB of space, in the container 17 GB.

| Directly on your computer | |
|---|---|
| Stop it | `try/start.sh stop` |
| Delete it | `try/start.sh delete`, then the folder `iii-try` itself |
| Another port | `TRY_PORT=18200 try/start.sh` (stopping needs no port) |
| With the browser worker too | `TRY_MORE=browser try/start.sh` |

## What it touches

- Everything it makes stays in this folder, and nothing is installed for the whole system. The engine, the programs, the downloads and your data are in `.try/`; `try/start.sh delete` removes that. The packages (`node_modules`) and built pages (`dist`) lie beside the code and go with the folder.
- It has an engine, ports and a home folder of its own and starts with an empty environment. So it finds no logins or keys of yours, and it never connects to an iii you already run. If something answers on its ports, it stops and says so. Besides 18113 these are 18134 for the engine and 18180 for the made-up model; `TRY_ENGINE_PORT` and `TRY_MODEL_PORT` change them.
- It listens on 127.0.0.1 only, sends no telemetry and doesn't update itself. The engine is iii's own release, checked by its checksum.
- The first start downloads what it builds with: Rust, the engine and the packages, from GitHub, crates.io and npm. After that it asks no other address by itself. So three things iii normally fetches are off: the list of known models, the small model for searching by meaning, and the skill catalogue.
- Agents ask before they change something, as iii does by default. Outside the container that's the only thing between an agent and your files: the home folder of its own keeps your settings out of it, but doesn't lock anything.
- The chats are made up, and so is the model: its answers are written down in `try/model.mjs`. For a real model, type a key of your own into Settings. It stays in `.try/`.

## Ten things to try first

Start with the sample chats and the default settings. Point at an icon to see its name. If you changed the port, use yours in the links below.

### 1. Copy a whole table from a reply

Choose a format for a spreadsheet, a document or another chat. The rows and columns stay together.

Open **Which way to page the order list**. Type `Compare them in a table` and press **Enter**. When the reply ends, point at the new table with the **Good for** column and click **Copy table** at the bottom right.

The menu offers **Copy as Markdown**, **Copy as CSV**, **Copy as HTML** and **Copy for chat apps**. Press **Esc** to close the menu without copying anything.

[#3276](https://github.com/iii-hq/workers/pull/3276)

![The order list comparison with four ways to copy the table](try/pictures/01-table.png)

### 2. Stop a reply and keep the next question

You can stop a long answer without losing the message you wrote while you waited.

Open **The delivery times are wrong on Sundays**. Send `A long story` with **Enter**. As soon as **Part 1** appears, type `Next?` and press **Ctrl+Enter** (**⌘+Enter** on a Mac) to put it in the queue. Once `Next?` appears above the empty message box, click the square button (**Stop generating**). You have about 15 seconds; if the story is over, just send it again.

The story stops. Your question stays in the chat marked **Paused**, ready for you to edit or send later.

[#3207](https://github.com/iii-hq/workers/pull/3207) · [#2728](https://github.com/iii-hq/workers/pull/2728)

![The unfinished story with Next? paused above the message box](try/pictures/02-paused.png)

### 3. Keep a chat at the top

A pinned chat stays in reach as other chats get new replies.

Open **Names for the harbour shop**. Right-click its row in the chat list and choose **Pin**. The chat moves to **Pinned** at the top. Click **Undo** in the notice to put it back.

[#2739](https://github.com/iii-hq/workers/pull/2739) · [#3573](https://github.com/iii-hq/workers/pull/3573) · [#3568](https://github.com/iii-hq/workers/pull/3568)

![The shop names chat under Pinned with Undo still in reach](try/pictures/03-pinned.png)

### 4. See when the agent will ask

Each permission mode has a short explanation right where you write.

Open **A long chat to scroll**. Click **Manual** beside the message box. Read the lines under **Manual**, **Auto** and **Full**. For example, **Auto** says “Allowed functions run, the rest ask.” Press **Esc** to keep **Manual**.

[#2823](https://github.com/iii-hq/workers/pull/2823) · [#2918](https://github.com/iii-hq/workers/pull/2918)

![The three permission modes with a sentence about each one](try/pictures/04-permissions.png)

### 5. Read the code beside the answer

A file name in a reply can take you straight to the line the agent meant.

Open **Count the cart in cents**. In the first reply, click **src/cart.ts:3** just below the code. The editor opens beside the chat at line 3 of **cart.ts**, where the `total` function starts. Use the × at the top right of the panel to close it when you’re done.

[#2658](https://github.com/iii-hq/workers/pull/2658) · [#2693](https://github.com/iii-hq/workers/pull/2693)

![The cart explanation beside the total function in cart.ts](try/pictures/05-cart.png)

### 6. Ask a question on the side

A side chat knows the main conversation up to the point where you open it. You choose which replies to bring back.

In **Count the cart in cents**, send `What can you do?` with **Enter** and wait for the answer to finish. Click **Show context pane** if the pane is closed. Under **Related chats**, click **New**. Type `Write the code` in **Ask aside…** and press **Enter**.

The side chat shows the cart function with **Bring back** below it. The main chat still ends with the list of things to try.

[#2934](https://github.com/iii-hq/workers/pull/2934) · [#3414](https://github.com/iii-hq/workers/pull/3414)

![The cart function in a side chat with Bring back below the reply](try/pictures/06-side-chat.png)

### 7. Find the work that needs you

You can check your assignments and review requests separately. The filters work without a GitHub account.

Open [Issues](http://127.0.0.1:18113/#/issues), click **Filters** and point at **Whose**. Look for **Assigned to me** and **Opened by me**. Then open [Pull requests](http://127.0.0.1:18113/#/pull-requests), click **Filters** and point at **Whose** again.

This time **Whose** also offers **Waiting for my review**. Both pages say that nothing could be read and that `gh` isn't signed in. That's expected here, please leave it that way: the sample has no GitHub account.

[#3055](https://github.com/iii-hq/workers/pull/3055) · [#3039](https://github.com/iii-hq/workers/pull/3039)

![The Whose menu on Pull requests with Waiting for my review](try/pictures/07-filters.png)

### 8. Jump between mentions in a long chat

You can find an earlier reply without scrolling back through every message.

Open [Chats](http://127.0.0.1:18113/#/chat) and choose **A long chat to scroll**. Click in the message box, press **Ctrl+F** (**⌘+F** on a Mac) and type `crates` in **Find in chat**. Press **Enter** to move to the next match or **Shift+Enter** to go back.

The chat highlights the word and shows your place among 30 matches. It starts near the end, where the chat is open.

[#3040](https://github.com/iii-hq/workers/pull/3040)

![Find in chat counting 30 matches for crates and highlighting the current one](try/pictures/08-find.png)

### 9. Give long replies more room

You can give messages and the box you write in more space on a wide screen. The choice stays on this device.

Open [Settings](http://127.0.0.1:18113/#/configuration). Under **General**, find **Appearance** and scroll to **Chat width**. Click **Comfortable**, choose **Wide**, then open the list again.

**Wide** is selected between **Comfortable** and **Full**. Go back to a chat to see it; the wider your window, the more it does. The small arrow beside the list sets it back.

[#2781](https://github.com/iii-hq/workers/pull/2781)

![Chat width set to Wide in the Appearance settings](try/pictures/09-width.png)

### 10. Try a different ending on a phone

A fork gives you a copy up to a reply you choose. The original keeps the rest of the conversation.

Open [Chats](http://127.0.0.1:18113/#/chat) and choose **Names for the harbour shop**. Make the window as narrow as it goes, until the chat fills it. Click the three dots (**More reply actions**) below the list of five names and choose **Fork from this response**.

The copy ends at the five names, before “Tidehouse it is.” The chat name beside **Forked from** links back to the original.

[#3020](https://github.com/iii-hq/workers/pull/3020) · [#2980](https://github.com/iii-hq/workers/pull/2980) · [#3018](https://github.com/iii-hq/workers/pull/3018)

![A phone-width fork ending at the five names with a link back to the original chat](try/pictures/10-fork.png)
