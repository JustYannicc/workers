# iii-person-approval

For a worker whose functions a person decides one call at a time. Such a function
runs only on an answer that the approval gate signed, to exactly this call, after a
person was shown all of it, once. What an approval policy says of it does not
matter then.

**Linked by path in this repository, never published:**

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
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Request {
    item: String,
}

let handler = move |whole: Whole<Request>| async move {
    let line = check_line(line_of(whole.call())).map_err(refused)?;
    let yes = take_yes(&iii, "shop::order", &whole, &line).await?;
    order(yes, whole.call()).await
};
```

- **`Whole<T>`** is a `T` to the outside, and keeps the call as it came. The yes is
  to that. A struct drops what it doesn't know, and a digest of it would be of
  something else. Nobody can change one of the two without the other.
- **`T` wants `#[serde(deny_unknown_fields)]`,** and so does each struct inside it:
  without it a misspelt field is left out in silence, and the person allowed
  something else than what is done. What the engine adds to a call,
  `_caller_worker_id`, is taken out before `T` is read.
- **A call that can't be read** is an error that says where and what was expected, such
  as `now.price: a value of another kind, expected u64`, and never what was given:
  errors go into the traces. What a function is called with goes there too, unless
  the worker sets `III_DISABLE_TRACE_PAYLOADS=1` before it connects. One that takes a
  person's words does.
- **`take_yes`** wants a `Line`, which only `check_line` makes: what a person reads of
  this call, the same that its describer answers. So no yes is taken for a call that
  nobody could read. It calls `approval::receipt::consume` and answers a `Yes`, which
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
  **`register_describer`** registers the function that writes the line. Both take the
  id of the function itself, and panic when they are given its describer's.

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
| `line` | What the person reads, from the call alone. None refuses it as `too_long`, and signs that nobody sees or that turn the text around as `unreadable`. `quoted` writes those by number, for a name that somebody chose |
| `look` | Reads `now` again after the yes. It is not given what the caller claimed. Where anything is otherwise: `not_what_was_approved`, and nothing is changed |
| `act` | Takes an `Approved`, which only comes from a yes and a look that found the same. The `Yes` comes out of it with the parts, for what sends the request |

Register `answer::<F>` as the function with `mark::<F>` in its metadata, and
`describe::<F>` with `register_describer`.

Both structs want `#[serde(deny_unknown_fields)]`, and each struct inside them. A
test with `loose_parts::<F>()` finds one that has it not, and a part that can be
anything.

## From another repository

A worker elsewhere takes it by commit, with all 40 characters and the same one in
both places. Pin the full commit, never the tag: that only keeps the commit there,
which could disappear once it is on no branch any more. The tags are
`person-approval-1` and so on.

```toml
[dependencies]
iii-person-approval = { git = "https://github.com/JustYannicc/workers", rev = "<commit>" }
iii-sdk = "=0.27.0"
schemars = "0.8"

[dev-dependencies]
iii-person-approval = { git = "https://github.com/JustYannicc/workers", rev = "<commit>", features = ["testing"] }
```

`iii-sdk` and `schemars` have to be the versions that this crate has: with another
one, its `IIIClient` is another type.

**It registers two functions,** here `shop::order` and `shop::order::describe`:

```rust
let mut metadata = json!({ "title": "Order" });
mark_as(&mut metadata, Mark::Spends, "shop::order");
let order = RegisterFunction::new_async(handler).metadata(metadata);
iii.register_function("shop::order", order);

register_describer(&iii, "shop::order", |arguments| async move {
    match serde_json::from_value::<Request>(arguments) {
        Ok(call) => line_of(&call),
        Err(_) => "Shop: refused, whatever you say. It can't be read.".into(),
    }
});
```

`line_of` is the worker's own, one for both: it gets the call that waits, and
makes one line of at most 256 characters with all that a person has to know. It
changes nothing and answers at once: a gate waits half a second in all. A function
that is an `Asks` has it in `describe::<F>`.

- **`check_line`** gives a `Line` when a person can read it as it is: not empty, not too
  long, and without signs that nobody sees. A longer one is cut by the gate, and a
  person could allow what is cut off unread. So `take_yes` wants a `Line`, and a call
  without one is refused, whatever a person says. That it is the line of this call is
  up to the worker.
- **`quoted`** is for a name or a text that somebody chose. It stands in quotes, and a
  sign in it that nobody sees is written by its number, `\u200c`. Some names have one
  by right, and emoji stay as they are.

**Without a describer that the gate takes, a person decides on the bare arguments,**
and nobody is told why. The gate takes one that says `read_only: true`, that the same
worker registered, and that has what the function has before its first `::`.
`register_describer` sees to the first and the last, and panics for a function without
`::` in its name, which gets no describer. The second is yours: give it the client
that the function is registered with. A describer that a worker registers by
itself is called as `describer_of` says, and has
`{ "internal": true, "read_only": true }` for its metadata.

**The mark says what the function does in a person's name:** `Spends` their money,
`Sends` something to somebody or takes it from them, `ActsPhysically`,
`Administers`, or `DeletesForGood`.

The gate holds a call only if its settings say so: whoever runs it puts
`shop::order` into `always_ask`. A call that isn't held has no yes, and is refused.
**The exact name, never `shop::*`:** that holds the describer as well, and then there
is no line.

**The key comes from whoever runs the gate.** They give each worker the public half,
as said above. The private half stays with the gate; no worker needs it.

**Before it acts,** in this order and in the handler itself:

1. Refuse what can't be done, whatever a person says, and a call whose line doesn't
   pass `check_line`. That uses up no yes. `refused` makes an error of it.
2. `take_yes(&iii, "shop::order", &whole, &line).await?`. The id is the one the function
   is registered under. From here on the yes is gone, whatever comes after.
3. Read again what the person was told and what may be otherwise by now. Stop where
   it is.
4. Act once, on what `whole.call()` holds. Hand the `Yes` over by value to what
   sends the request: `async fn send(yes: Yes<'_>, order: &Request)`. Then nothing
   gets there without one, and a second request with the same yes doesn't compile.
   Nor does a yes that is kept for longer than the `Whole` it was given for.
5. No type sees what an HTTP client does by itself. Switch its retries and its
   redirects off for that request, or one yes can become two.

Where nobody knows afterwards whether it was done, say that, and don't try again.
`answer::<F>` does the first three for an `Asks`, and hands its `act` the rest.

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
