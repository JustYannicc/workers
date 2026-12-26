//! Whether a person allowed exactly this call: asked of the approval gate, which
//! keeps a receipt of each yes and hands it out once. Written after
//! `person-approval`'s `approval.ts` and `ways.ts`, and stricter in two things:
//! without the gate's key nothing is taken, and only a yes of somebody who was
//! shown the whole call counts.

use std::marker::PhantomData;

use iii_sdk::errors::Error;
use iii_sdk::{CallRequest, IIIClient, InvocationCtx, current_invocation};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::call::Whole;
use crate::canonical::{arguments, canonical_json, digest};
use crate::key::{ReceiptKey, has_signed, receipt_key};
use crate::signs::Line;
use crate::{NOTHING, failure};

const CONSUME: &str = "approval::receipt::consume";
const WITHIN_MS: u64 = 2_000;
/// The code of every refusal here. The message says which one it is.
pub const NEEDS_APPROVAL: &str = "needs_approval";

/// Who runs a call that a person decided, and the name its session has in the
/// call's metadata: the harness for one of a chat, the gate itself for one that
/// came from outside. Both have to fit. Neither proves the yes; the signature
/// does.
const WAYS: [(&str, &str); 2] = [
    ("harness", "__harness_session"),
    ("approval-gate", "__approval_session"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Why {
    NotThroughHarness,
    CallerUnnamed,
    OtherFunction,
    NoKey,
    UnusableKey,
    NotAllowed,
    AllowUsed,
    ArgumentsChanged,
    NotShownWhole,
    Unsigned,
    NoReceipts,
    GateUnavailable,
}

impl Why {
    /// Its name, and what to do.
    fn words(self) -> (&'static str, &'static str) {
        match self {
            Self::NotThroughHarness => (
                "not_through_harness",
                "It runs only as a call of a chat, or of a client the approval gate knows, that a person allowed",
            ),
            Self::CallerUnnamed => (
                "caller_unnamed",
                "The engine did not say who called; call it again",
            ),
            Self::OtherFunction => (
                "other_function",
                "The worker asks about another function than the one that was called",
            ),
            Self::NoKey => (
                "receipt_unsigned",
                "This worker has no key to check a person's yes with; whoever runs it names the file in APPROVAL_RECEIPT_KEY_FILE",
            ),
            Self::UnusableKey => (
                "receipt_unsigned",
                "The file with the key to check a person's yes with can't be used; whoever runs this worker has to correct it",
            ),
            Self::NotAllowed => (
                "not_allowed",
                "Your person has to allow exactly this call, each time anew",
            ),
            Self::AllowUsed => (
                "allow_used",
                "What your person allowed ran once already; ask again for another",
            ),
            Self::ArgumentsChanged => (
                "arguments_changed",
                "Your person allowed another call than this one",
            ),
            Self::NotShownWhole => (
                "not_shown_in_full",
                "Your person has to see the whole call before they allow it",
            ),
            Self::Unsigned => (
                "receipt_unsigned",
                "The answer to whether your person allowed it is not signed by the approval gate",
            ),
            Self::NoReceipts => (
                "no_receipts",
                "No approval gate that can tell what a person allowed runs here",
            ),
            Self::GateUnavailable => (
                "gate_unavailable",
                "The approval gate did not answer; try again later",
            ),
        }
    }
}

impl From<Why> for Error {
    fn from(why: Why) -> Self {
        let (name, words) = why.words();
        failure(NEEDS_APPROVAL, format!("{NOTHING} {words}. ({name})"))
    }
}

/// A person's yes to one call, taken from the gate. Only [`take_yes`] makes one.
/// What sends a request takes it by value, and then nothing is sent without one:
///
/// ```
/// # use iii_person_approval::{Whole, Yes, check_line, refused, take_yes};
/// # use iii_sdk::{IIIClient, errors::Error};
/// # fn send(_: Yes<'_>, _: &str) {}
/// async fn order(iii: &IIIClient, whole: Whole<String>) -> Result<(), Error> {
///     let line = check_line(format!("Shop: {}", whole.call())).map_err(refused)?;
///     let yes = take_yes(iii, "shop::order", &whole, &line).await?;
///     send(yes, whole.call());
///     Ok(())
/// }
/// ```
///
/// One yes is for one request:
///
/// ```compile_fail,E0382
/// # use iii_person_approval::{Whole, Yes, check_line, refused, take_yes};
/// # use iii_sdk::{IIIClient, errors::Error};
/// # fn send(_: Yes<'_>, _: &str) {}
/// async fn order(iii: &IIIClient, whole: Whole<String>) -> Result<(), Error> {
///     let line = check_line(format!("Shop: {}", whole.call())).map_err(refused)?;
///     let yes = take_yes(iii, "shop::order", &whole, &line).await?;
///     send(yes, whole.call());
///     send(yes, whole.call());
///     Ok(())
/// }
/// ```
///
/// And it ends with the [`Whole`] that it was given for:
///
/// ```compile_fail,E0515
/// # use iii_person_approval::{Whole, Yes, check_line, refused, take_yes};
/// # use iii_sdk::{IIIClient, errors::Error};
/// async fn keep(iii: &IIIClient, whole: Whole<String>) -> Result<Yes<'static>, Error> {
///     let line = check_line(format!("Shop: {}", whole.call())).map_err(refused)?;
///     let yes = take_yes(iii, "shop::order", &whole, &line).await?;
///     Ok(yes)
/// }
/// ```
#[derive(Debug)]
pub struct Yes<'call> {
    function: String,
    call: PhantomData<&'call ()>,
}

impl Yes<'_> {
    /// The function it was given for.
    pub fn function(&self) -> &str {
        &self.function
    }
}

/// The session a call of `function` was decided in.
fn session_of(call: Option<&InvocationCtx>, function: &str) -> Result<String, Why> {
    let call = call.ok_or(Why::NotThroughHarness)?;
    if call.function_id != function {
        return Err(Why::OtherFunction);
    }
    let stamped = |(worker, stamp): &(&'static str, &str)| {
        let session = call.metadata.as_ref()?.get(*stamp)?;
        Some((*worker, session.as_str().unwrap_or_default().to_string()))
    };
    let mut found = WAYS.iter().filter_map(stamped);
    let (worker, session) = found.next().ok_or(Why::NotThroughHarness)?;
    if found.next().is_some() || session.is_empty() {
        return Err(Why::NotThroughHarness);
    }
    let caller = call.caller.as_ref().and_then(|c| c.worker_name.as_deref());
    match caller {
        None | Some("") => Err(Why::CallerUnnamed),
        Some(name) if name == worker => Ok(session),
        Some(_) => Err(Why::NotThroughHarness),
    }
}

/// One question to the gate: did a person allow exactly this? All that is asked
/// and all that has to be signed is put together here.
struct Question<'a> {
    /// New for each question, so that no answer fits twice.
    nonce: String,
    session: String,
    function: &'a str,
    arguments: Value,
}

impl Question<'_> {
    fn payload(&self) -> Value {
        json!({
            "session_id": self.session,
            "function_id": self.function,
            "arguments": self.arguments,
            "nonce": self.nonce,
            "signed_only": true,
            "shown_whole": true,
        })
    }

    /// What the gate signs when the answer is yes. All of it is what was asked,
    /// but for the time.
    fn signed_text(&self, consumed_at: i64) -> String {
        canonical_json(&json!({
            "v": 1,
            "approved": true,
            "nonce": self.nonce,
            "session_id": self.session,
            "function_id": self.function,
            "namespace": null,
            "arguments_digest": digest(&self.arguments),
            "consumed_at": consumed_at,
            "shown_whole": true,
        }))
    }

    /// Nothing in a yes is believed without the signature, and that is over what
    /// was asked, never over what the answer says was asked.
    fn judge(&self, answer: &Answer, key: &[u8; 32]) -> Result<(), Why> {
        if !answer.approved {
            return Err(match answer.refused.as_deref() {
                Some("used") => Why::AllowUsed,
                Some("arguments_changed") => Why::ArgumentsChanged,
                Some("not_shown_whole") => Why::NotShownWhole,
                Some("unsigned") => Why::Unsigned,
                _ => Why::NotAllowed,
            });
        }
        if answer.shown_whole != Some(true) {
            return Err(Why::NotShownWhole);
        }
        let signed = answer.consumed_at.zip(answer.signature.as_deref());
        let (consumed_at, signature) = signed.ok_or(Why::Unsigned)?;
        if has_signed(key, &self.signed_text(consumed_at), signature) {
            Ok(())
        } else {
            Err(Why::Unsigned)
        }
    }
}

/// What the gate says.
#[derive(Debug, Default, Deserialize)]
struct Answer {
    approved: bool,
    #[serde(default)]
    refused: Option<String>,
    #[serde(default)]
    consumed_at: Option<i64>,
    #[serde(default)]
    shown_whole: Option<bool>,
    #[serde(default)]
    signature: Option<String>,
}

/// Takes the person's yes to this call of `function`, once: it is gone then,
/// whatever becomes of the call. Only within the handler of that function, whose
/// caller it looks at. `line` is what a person reads of this call: a call without one
/// is refused before, and costs nobody a yes.
pub async fn take_yes<'call, T>(
    iii: &IIIClient,
    function: &str,
    whole: &'call Whole<T>,
    _line: &Line,
) -> Result<Yes<'call>, Error> {
    let session = session_of(current_invocation().as_ref(), function)?;
    // Before the gate is asked, so that a missing key costs nobody a yes.
    let key = match receipt_key() {
        ReceiptKey::Key(key) => key,
        ReceiptKey::None => return Err(Why::NoKey.into()),
        ReceiptKey::Unusable => return Err(Why::UnusableKey.into()),
    };
    let question = Question {
        nonce: hex::encode(rand::random::<[u8; 16]>()),
        session,
        function,
        arguments: arguments(whole.given()),
    };
    let answer = iii
        .call(CallRequest {
            timeout_ms: Some(WITHIN_MS),
            ..CallRequest::new(CONSUME, question.payload())
        })
        .await;
    let answer = answer.map_err(|error| match error {
        Error::Remote { code, .. } if code == "function_not_found" => Why::NoReceipts,
        _ => Why::GateUnavailable,
    })?;
    let answer: Answer = serde_json::from_value(answer).map_err(|_| Why::GateUnavailable)?;
    question.judge(&answer, key)?;
    Ok(Yes {
        function: function.to_string(),
        call: PhantomData,
    })
}

/// One that nobody gave, for the tests of what comes after it.
#[cfg(test)]
pub(crate) fn a_yes(function: &str) -> Yes<'static> {
    Yes {
        function: function.to_string(),
        call: PhantomData,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::key::parse;

    fn call(caller: Option<&str>, metadata: Value) -> InvocationCtx {
        let caller = json!({ "worker_id": "w_1", "worker_name": caller });
        InvocationCtx {
            function_id: "shop::order".into(),
            invocation_id: "i_1".into(),
            caller: serde_json::from_value(caller).unwrap(),
            activation: None,
            observe_depth: 0,
            metadata: Some(metadata),
            traceparent: None,
            baggage: None,
        }
    }

    #[test]
    fn the_caller_and_the_stamp_are_of_the_same_way() {
        let chat = json!({ "__harness_session": "s_1" });
        let gate = json!({ "__approval_session": "g_1" });
        let both = json!({ "__harness_session": "s_1", "__approval_session": "g_1" });
        let of = |caller, metadata: &Value| {
            session_of(Some(&call(caller, metadata.clone())), "shop::order")
        };
        assert_eq!(of(Some("harness"), &chat), Ok("s_1".into()));
        assert_eq!(of(Some("approval-gate"), &gate), Ok("g_1".into()));
        for (caller, metadata) in [
            (Some("harness"), &gate),
            (Some("approval-gate"), &chat),
            (Some("harness"), &both),
            (Some("approval-gate"), &both),
            (Some("somebody"), &chat),
            (Some("harness"), &json!({})),
            (Some("harness"), &json!({ "__harness_session": "" })),
            (Some("harness"), &json!({ "__harness_session": 1 })),
            (Some("harness"), &json!(null)),
        ] {
            let said = of(caller, metadata);
            assert_eq!(said, Err(Why::NotThroughHarness), "{caller:?} {metadata}");
        }
        assert_eq!(of(None, &chat), Err(Why::CallerUnnamed));
        assert_eq!(of(Some(""), &chat), Err(Why::CallerUnnamed));
        assert_eq!(session_of(None, "shop::order"), Err(Why::NotThroughHarness));
        let other = session_of(Some(&call(Some("harness"), chat)), "shop::close");
        assert_eq!(other, Err(Why::OtherFunction));
    }

    fn question<'a>(function: &'a str, given: &str) -> Question<'a> {
        Question {
            nonce: "n".into(),
            session: "s_1".into(),
            function,
            arguments: arguments(&serde_json::from_str(given).unwrap()),
        }
    }

    #[test]
    fn a_no_says_which_one_it_is() {
        let asked = question("shop::order", "{}");
        let of = |answer: Value| {
            let answer: Answer = serde_json::from_value(answer).unwrap();
            asked.judge(&answer, &[0; 32]).unwrap_err()
        };
        for (refused, why) in [
            (json!("no_allow"), Why::NotAllowed),
            (json!("used"), Why::AllowUsed),
            (json!("arguments_changed"), Why::ArgumentsChanged),
            (json!("not_shown_whole"), Why::NotShownWhole),
            (json!("unsigned"), Why::Unsigned),
            (json!("something new"), Why::NotAllowed),
            (json!(null), Why::NotAllowed),
        ] {
            let said = of(json!({ "approved": false, "refused": refused }));
            assert_eq!(said, why, "{refused}");
        }
        // One that doesn't know the question, and one that signs nothing.
        assert_eq!(of(json!({ "approved": true })), Why::NotShownWhole);
        let part = json!({ "approved": true, "shown_whole": false });
        assert_eq!(of(part), Why::NotShownWhole);
        let bare = json!({ "approved": true, "shown_whole": true });
        assert_eq!(of(bare), Why::Unsigned);
        let made_up =
            json!({ "approved": true, "shown_whole": true, "consumed_at": 1, "signature": "AA==" });
        assert_eq!(of(made_up), Why::Unsigned);
    }

    /// Answers that were signed by the other program, each to one question.
    #[test]
    fn a_signed_yes_is_to_one_question_and_to_no_other() {
        let examples: Value =
            serde_json::from_str(include_str!("../tests/fixtures/receipts.json")).unwrap();
        let key = parse(examples["public_key"].as_str().unwrap()).unwrap();
        let of = |one: &Value| {
            let text = |name: &str| one[name].as_str().unwrap().to_string();
            let asked = Question {
                nonce: text("nonce"),
                session: text("session_id"),
                function: "github::collaborator::remove",
                arguments: arguments(&serde_json::from_str(&text("sent")).unwrap()),
            };
            assert_eq!(asked.function, one["function_id"]);
            let answer = Answer {
                approved: true,
                refused: None,
                consumed_at: one["consumed_at"].as_i64(),
                shown_whole: Some(true),
                signature: Some(text("signature")),
            };
            (asked, answer)
        };
        for one in examples["signed"].as_array().unwrap() {
            let (asked, answer) = of(one);
            assert_eq!(asked.signed_text(answer.consumed_at.unwrap()), one["text"]);
            asked.judge(&answer, &key).unwrap();
            // Each thing it is about, one at a time.
            let (mut nonce, _) = of(one);
            nonce.nonce = "0".repeat(32);
            let (mut session, _) = of(one);
            session.session = "s_2".into();
            let (mut function, _) = of(one);
            function.function = "github::collaborator::list";
            let (mut call, _) = of(one);
            call.arguments = json!({ "another": true });
            for other in [nonce, session, function, call] {
                let said = other.judge(&answer, &key).unwrap_err();
                assert_eq!(said, Why::Unsigned, "{}", other.payload());
            }
            let later = Answer {
                consumed_at: answer.consumed_at.map(|at| at + 1),
                ..answer
            };
            assert_eq!(asked.judge(&later, &key).unwrap_err(), Why::Unsigned);
        }
        // The same call, allowed by somebody who was shown a part of it.
        let (asked, answer) = of(&examples["shown_in_part"]);
        assert_eq!(asked.judge(&answer, &key).unwrap_err(), Why::Unsigned);
    }
}
