---
name: writing
description: >-
  Write a short title for any text (a note, a capture, an email), or give a
  worker drafts of its own kind of text (a commit message, a reply) in the
  person's style, or check whether an agent's last turn shows that a goal is
  met, with the project's one small writing model, without a conversation and
  without choosing a model.
---

# writing

One small model writes the short texts of a project: `writing::title` names a text, `writing::draft` writes one from its material in the person's style, and `writing::check` says whether the end of an agent's turn shows that a goal is met. Their registered descriptions say how to call them.

It needs `llm-router` with a provider that is signed in.

## When to Use

- A worker saves something a person wrote or said and needs a title for it.
- A list shows texts that have no name of their own.
- A worker has a box a person writes in, such as a commit message, and offers to draft it.
- A worker lets an agent go on until a goal is met, and has to know after each turn whether it is.

## Boundaries

- It only returns the text. Saving or sending it is the caller's job, and sending is the person's decision.
- `writing::draft` is for workers. The default permissions deny it to agents, because it spends the person's model budget; write the text yourself.
- `writing::check` is for workers too, and denied to agents by default. It judges the text it gets and looks at nothing else. Only `met: true` means met: never take `null` or an error for it. With `asks: true` the agent waits for the person, so start no turn.
- It does not answer a text. Use `router::complete` for other model calls of a worker.

## Add a kind of text

`email`, `message`, `invitation`, `ticket` and `release-notes` are there already; bring one of these ids only to replace its rules while your worker runs.

Put `writing_kind` into the metadata of a function your worker registers anyway: `{ id, label, instructions, template?, max_chars?, max_input_chars? }`. Any other field makes it invalid: `writing::kinds` lists it under `refused` with the reason. Then call `writing::draft` with that `id` as `kind`. Send `scope`, from general to specific, such as `["project:prj_1", "repo:owner/name"]`, so the person can have other settings per project or repository.
