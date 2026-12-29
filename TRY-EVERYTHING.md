# Try it: our open pull requests, all together

This branch is iii's `main` (68ab260a7e) with **840 of our open pull requests at iii-hq/workers** in it, as of 29 December 2026. It's there so you can start iii once and see them work together. A few are left out. [The list of those that are in](try/PULL-REQUESTS.md) names each one with the commit it stands at.

**It's for trying only.** iii has not reviewed or merged it, and nobody should merge this branch: the pull requests go in one by one, as always. Use no real accounts and no real data in it.

## Start it

**In a container (recommended).** An agent with a shell can do whatever the person can do who started it. In a container that's only the container.

```bash
docker build -t iii-try -f try/Dockerfile .
docker run --rm -it -p 127.0.0.1:18113:18113 -v iii-try:/iii/.try iii-try
```

**Or directly on your computer**, with [Node 22](https://nodejs.org), [rustup](https://rustup.rs) and git installed:

```bash
try/start.sh
```

Then open **http://127.0.0.1:18113**.

The first start builds the console and its workers from source. That is the long part: TIME_FIRST. After that a start takes TIME_NEXT.

| | |
|---|---|
| Stop it | `try/start.sh stop` |
| Delete everything it made | `try/start.sh delete` |
| Another port | `TRY_PORT=18200 try/start.sh` |
| More workers | `TRY_MORE="browser voice" try/start.sh` |

## What it touches

- Everything it makes is in the folder `.try/`: the engine, the programs, the packages, the data. Nothing is installed for the whole system.
- It has an engine, ports and a home folder of its own and starts with an empty environment. So it finds no logins or keys of yours, and it never connects to an iii you already run. If something answers on its ports, it stops and says so.
- It listens on 127.0.0.1 only, sends no telemetry and doesn't update itself. The engine is iii's own release, checked by its checksum.
- Agents ask before they change something, as iii does by default.
- The chats are made up, and so is the model: its answers are written down in `try/model.mjs`. For a real model, type a key of your own into Settings. It stays in `.try/`.

## Ten things to try first

_The ten things follow with their pictures._

