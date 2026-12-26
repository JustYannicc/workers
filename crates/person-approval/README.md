# iii-person-approval

For a worker whose functions a person decides one call at a time. Such a function
runs only on an answer that the approval gate signed, to exactly this call, after a
person was shown all of it, once. What an approval policy says of it does not
matter then.

**Linked by path, never published:**

```toml
# <worker>/Cargo.toml
[dependencies]
iii-person-approval = { path = "../crates/person-approval" }

[dev-dependencies]
iii-person-approval = { path = "../crates/person-approval", features = ["testing"] }
```

The form of a call, its digest and the signed text are those of
[`person-approval`](https://github.com/JustYannicc/iii-workers/tree/main/packages/person-approval),
for workers in TypeScript. `tests/fixtures/receipts.json` was made with it, and the
tests hold this crate to it. The gate's form is the one that counts, and that takes
numbers as `serde_json` does. So the two part where a number was written as
JavaScript never writes one (`1e17`), or is a whole one above 2^53 that JavaScript
can't hold. Then a yes doesn't fit, and the call is refused.

## The check by itself

```rust
let handler = move |whole: Whole<Request>| async move {
    let yes = take_yes(&iii, "shop::order", &whole).await?;
    order(yes, whole.call()).await
};
```

- **`Whole<T>`** is a `T` to the outside, and keeps the call as it came. The yes is
  to that. A struct drops what it doesn't know, and a digest of it would be of
  something else. Nobody can change one of the two without the other.
- **`take_yes`** calls `approval::receipt::consume` and answers a `Yes`, which
  nothing else makes and nobody can copy. Let what sends the request take it by
  value: then nothing is sent without one, and one yes gives one request. It ends
  with the `Whole` that it was given for. It belongs to one function
  (`yes.function()`), which has to be the one that was called. Who called is read
  from the invocation, so it has to run in the handler and not in a task that the
  handler starts.
- **A call counts** when the harness or `approval-gate` made it, each with its own
  session in the metadata. Then the gate has to say yes to this session, this
  function and these arguments, with a number that is new each time, and sign that.
- **Everything else is `needs_approval`,** with what to do and one of these names in
  the message: `not_through_harness`, `caller_unnamed`, `not_allowed`, `allow_used`,
  `arguments_changed`, `not_shown_in_full`, `receipt_unsigned`, `other_function`,
  `no_receipts`, `gate_unavailable`.
- **`mark_as`** puts into the metadata of such a function what a gate and a guard go
  by: `on_behalf`, `asks_each_time`, `approval_describe` and `receipt_key`.

The worker needs the gate's public key, an Ed25519 key in SPKI PEM: in the file that
`APPROVAL_RECEIPT_KEY_FILE` names, or in `approval-receipt.pub` where it runs. It is
read once. Without it every call is refused, before the yes is taken.

## A whole function

Implement `Asks`: what is to be done (`Act`), what a person has to know of it
(`Now`), the line they read, the read after their yes, and the change itself. The
call is the fields of `Act` with `now` beside them.

| | |
| --- | --- |
| `wrong` | Why it is refused whatever a person says. The line says so to them, and no yes is used up |
| `line` | What the person reads, from the call alone. None refuses it as `too_long`, and signs that nobody sees or that turn the text around as `unreadable` |
| `look` | Reads `now` again after the yes. It is not given what the caller claimed. Where anything is otherwise: `not_what_was_approved`, and nothing is changed |
| `act` | Takes an `Approved`, which only comes from a yes and a look that found the same. The `Yes` comes out of it with the parts, for what sends the request |

Register `answer::<F>` as the function and `describe::<F>` as its describer, and put
`mark::<F>` into the function's metadata: `on_behalf`, `asks_each_time`,
`approval_describe`, and `receipt_key` with what key there is.

Both structs want `#[serde(deny_unknown_fields)]`, and each struct inside them. A
test with `loose_parts::<F>()` finds one that has it not, and a part that can be
anything.

## Tests

With the feature `testing`:

- **`testing::Gate`** keeps one yes and signs its answer, or doesn't (`How`).
  `github/tests/asks.rs` runs a real worker with it. Its key can be read in the
  source, so it is for tests alone: no deployment may name it.
- **`testing::unshown::<F>`** names each part of a call that changes nothing in the
  line and has no reason why it needn't be there.
- **`testing::parts`** names each part of a call, those inside lists and of what can
  be left out too. Go through them to see that `look` reads each thing: change each
  behind the person's back.

What no test of this crate can tell: that the request carries what was asked for,
that the line is true, and that the mark is not too mild.
