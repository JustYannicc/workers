# iii-connection-owner

A worker that listens on 127.0.0.1 can be reached by every program on the
computer. This crate says which process has the other end of a connection, so
that a worker can let in one it knows and refuse the rest. It needs no root and
starts no program.

```rust
let connection = Connection::accepted(&stream)?; // what your listener accepted
match is_owned_by(&connection, &agent) {
    Answer::Yes(_) => serve(stream),
    Answer::No(owners) => tracing::warn!(?owners, "refused: another program"),
    Answer::Unknown(why) => tracing::warn!(%why, "refused: can't tell whose it is"),
}
```

- **`is_owned_by(connection, process)`** is `Yes` only when that process is the
  only one with the connection open. `is_owned_by_one_of` takes several, such as
  an agent and the programs it had started when you looked (`Process::family`).
- **`owners(connection)`** lists the processes.
- **A `Process` is a number and a start time.** Numbers are used again, start
  times aren't. `Started` is only for comparing: with another one, or with what a
  program wrote down about a process (`is_said_as`).

A process that is starting a program holds a copy of its parent's connections for
a moment. The question is therefore asked again for up to 200 ms before the
answer is anything but one owner. The calls block: from async code, use
`spawn_blocking`.

## What it can't do

- It sees only processes whose files it may look at: on both systems those of the
  same user. One it can't see is left out, so `Yes` means "the only one that can be
  seen". A process gets hold of another's connection only from that process.
- It says who has the connection now. A process can hand an open one on later.
- Programs of the same user that may trace each other (Linux with
  `kernel.yama.ptrace_scope` at 0) can act as each other. No check from outside
  sees that.

## Systems

| | Source |
|---|---|
| Linux | `/proc/<pid>/net/tcp`, `/proc/<pid>/fd`, `/proc/<pid>/stat`. The connection is looked up in the network of the process asked about, and has to be there with both ends, so it also works for a process in a network namespace of its own |
| macOS | `libproc`: `proc_pidinfo` and `proc_pidfdinfo` |
| others | every answer is `Unknown`; `SUPPORTED` is `false` |

IPv4 loopback only.
