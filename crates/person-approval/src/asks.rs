//! A function that a person decides, one call at a time.
//!
//! What a person reads is in the call: what is to be done and, under `now`, what
//! the caller read before. The line is made of those two, so it is never about
//! something that the yes doesn't cover. After the yes the worker reads the same
//! again by itself, and stops where anything is otherwise.
//!
//! [`Asks`] holds a function to that by its types:
//!
//! - [`Asks::look`] is not given what the caller claimed, so it can't hand it
//!   back. All of `now` is compared at once: no field can be forgotten.
//! - [`Asks::act`] takes an [`Approved`], which only [`answer`] makes, out of a
//!   yes that was taken and a look that found the same. The [`Yes`] comes out of it
//!   with the parts, for the one request that it allows.
//! - There is one line: [`describe`] hands it to a gate, and [`answer`] refuses a
//!   call that has none.
//!
//! What no type sees is up to a worker's tests: that the look reads each thing,
//! that the request carries what was asked for, and that the line is true.

use std::future::Future;

use iii_sdk::errors::Error;
use iii_sdk::{IIIClient, RegisterFunction};
use schemars::JsonSchema;
use schemars::r#gen::SchemaSettings;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::call::{Call, CallOf, Whole};
use crate::key::receipt_key;
use crate::receipt::{Yes, take_yes};
use crate::{NOTHING, failure};

/// As many characters as a gate shows of a line.
pub const LINE: usize = 256;
/// The code when something else is so by now than the person read.
pub const NOT_AS_APPROVED: &str = "not_what_was_approved";
/// The code when the line has no room for what a person must know.
pub const TOO_LONG: &str = "too_long";
/// The code when the line would not read as what it says.
pub const UNREADABLE: &str = "unreadable";
const UNSEEN: &str =
    "The line your person reads would have signs that nobody sees, or that turn the text around.";
const NO_ROOM: &str = "What your person has to know of it doesn't fit into the line they read. They can do it themselves.";

/// What a function does in a person's name: `on_behalf` of its metadata, by the
/// names that `iii-effect` gives them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    /// It costs money.
    Spends,
    /// It reaches somebody, or takes something from them.
    Sends,
    /// It does something in the physical world.
    ActsPhysically,
    /// It changes what somebody can do from then on, or what a system allows.
    Administers,
    /// What it takes can't be brought back.
    DeletesForGood,
}

impl Mark {
    fn name(self) -> &'static str {
        match self {
            Self::Spends => "spends",
            Self::Sends => "sends",
            Self::ActsPhysically => "acts_physically",
            Self::Administers => "administers",
            Self::DeletesForGood => "deletes_for_good",
        }
    }
}

/// Why a call is refused whatever a person says of it: a code, and the words.
pub type Wrong = (&'static str, String);

/// One such function.
pub trait Asks: Sized + Send + 'static {
    const ID: &'static str;
    const MARK: Mark;
    /// The name of the service, before the words of a line that says no.
    const SERVICE: &'static str;
    /// What it reaches the service with.
    type With: Sync;
    /// What is to be done. The request carries all of it.
    type Act: DeserializeOwned + JsonSchema + Send + Sync + 'static;
    /// What a person has to know of it, as it is now.
    type Now: DeserializeOwned + Serialize + JsonSchema + PartialEq + Send + Sync + 'static;
    type Done: Serialize + JsonSchema + Send + 'static;

    /// Why it is refused, whatever a person says. No yes is taken for it.
    fn wrong(act: &Self::Act, now: &Self::Now) -> Option<Wrong>;
    /// What a person reads. None when it has no room for what they must know.
    fn line(act: &Self::Act, now: &Self::Now) -> Option<String>;
    /// Reads `now`. An answer that isn't whole is an error, never less.
    fn look(
        with: &Self::With,
        act: &Self::Act,
    ) -> impl Future<Output = Result<Self::Now, Error>> + Send;
    fn act(
        with: &Self::With,
        approved: Approved<'_, Self>,
    ) -> impl Future<Output = Result<Self::Done, Error>> + Send;
}

/// A call that a person allowed, of which everything is still as they read it. Only
/// [`answer`] makes one, nobody can copy it, and it ends with the [`Whole`] that it
/// was made of.
pub struct Approved<'call, F: Asks> {
    act: &'call F::Act,
    now: &'call F::Now,
    yes: Yes<'call>,
}

impl<'call, F: Asks> Approved<'call, F> {
    fn of(
        yes: Yes<'call>,
        act: &'call F::Act,
        now: &'call F::Now,
        seen: &F::Now,
    ) -> Result<Self, Error> {
        if yes.function() != F::ID {
            let why = "The yes is to another function.";
            return Err(failure(NOT_AS_APPROVED, format!("{NOTHING} {why}")));
        }
        if now == seen {
            return Ok(Self { act, now, yes });
        }
        let value = |now: &F::Now| serde_json::to_value(now).unwrap_or_default();
        let mut names = Vec::new();
        differing(&value(now), &value(seen), "now", &mut names);
        Err(failure(
            NOT_AS_APPROVED,
            format!(
                "{NOTHING} Something else is so by now than your person read: {}. Read it again, then ask with what it says.",
                names.join(", ")
            ),
        ))
    }

    /// What was asked for, what is so, and the yes. What sends the request takes
    /// that by value.
    pub fn into_parts(self) -> (&'call F::Act, &'call F::Now, Yes<'call>) {
        (self.act, self.now, self.yes)
    }
}

/// The names of what is not the same, never the values: errors go into traces.
fn differing(one: &Value, other: &Value, at: &str, names: &mut Vec<String>) {
    match (one, other) {
        (Value::Object(one), Value::Object(other)) => {
            for (name, value) in one {
                let there = other.get(name).unwrap_or(&Value::Null);
                differing(value, there, &format!("{at}.{name}"), names);
            }
        }
        _ if one != other => names.push(at.to_string()),
        _ => {}
    }
}

/// Whether nobody sees that it is there, or it turns the text around it or ends its
/// line: with one of those a line reads as something else than it says. Those are
/// the controls, the formats, the two separators and what Unicode calls ignorable,
/// also the two that some emoji are made of. `unseen.json` holds this to them.
fn is_unseen(one: char) -> bool {
    matches!(
        one,
        '\u{0}'..='\u{1f}' | '\u{7f}'..='\u{9f}' | '\u{ad}' | '\u{34f}'
        | '\u{600}'..='\u{605}' | '\u{61c}' | '\u{6dd}' | '\u{70f}'
        | '\u{890}'..='\u{891}' | '\u{8e2}' | '\u{115f}'..='\u{1160}'
        | '\u{17b4}'..='\u{17b5}' | '\u{180b}'..='\u{180f}' | '\u{200b}'..='\u{200f}'
        | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{3164}'
        | '\u{fe00}'..='\u{fe0f}' | '\u{feff}' | '\u{ffa0}' | '\u{fff0}'..='\u{fffb}'
        | '\u{110bd}' | '\u{110cd}' | '\u{13430}'..='\u{1343f}'
        | '\u{1bca0}'..='\u{1bca3}' | '\u{1d173}'..='\u{1d17a}'
        | '\u{e0000}'..='\u{e0fff}'
    )
}

/// The line of a call, or why it is refused whatever a person says.
fn line_of<F: Asks>(act: &F::Act, now: &F::Now) -> Result<String, Wrong> {
    if let Some(wrong) = F::wrong(act, now) {
        return Err(wrong);
    }
    let no_room = || (TOO_LONG, NO_ROOM.to_string());
    let line = F::line(act, now).ok_or_else(no_room)?;
    if line.trim().is_empty() || line.chars().count() > LINE {
        return Err(no_room());
    }
    if line.chars().any(is_unseen) {
        return Err((UNREADABLE, UNSEEN.to_string()));
    }
    Ok(line)
}

/// A call of `F`, to its end. The yes comes first and only then the look: a call
/// that nobody allowed asks the service nothing. Only within the handler, whose
/// caller is looked at.
pub async fn answer<F: Asks>(
    iii: &IIIClient,
    with: &F::With,
    whole: Whole<CallOf<F>>,
) -> Result<F::Done, Error> {
    let Call { act, now } = whole.call();
    if let Err((code, why)) = line_of::<F>(act, now) {
        return Err(failure(code, format!("{NOTHING} {why}")));
    }
    let yes = take_yes(iii, F::ID, &whole).await?;
    let seen = F::look(with, act).await?;
    F::act(with, Approved::of(yes, act, now, &seen)?).await
}

/// What a person reads of a held call of `F`: for [`register_describer`]. It asks
/// nobody, so it is there at once.
pub fn describe<F: Asks>(arguments: Value) -> String {
    let no = |why: &str| format!("{}: refused, whatever you say. {why}", F::SERVICE);
    let line = match serde_json::from_value::<CallOf<F>>(arguments) {
        Ok(Call { act, now }) => match line_of::<F>(&act, &now) {
            Ok(line) => line,
            Err((_, why)) => no(&why),
        },
        Err(_) => no("It isn't a call that this function takes."),
    };
    shown(&line)
}

/// As much as a gate shows.
fn shown(line: &str) -> String {
    line.chars().take(LINE).collect()
}

/// The describer of `function`. A gate takes one only under the function's own
/// prefix and from the same worker, so its name is made here and never given.
///
/// # Panics
///
/// When `function` is a describer itself: a gate would look for one that isn't there,
/// and say so nowhere.
pub fn describer_of(function: &str) -> String {
    assert!(
        !function.ends_with("::describe"),
        "{function} is a describer: give the function that it describes"
    );
    format!("{function}::describe")
}

/// What a gate hands a describer: the call that waits.
#[derive(Deserialize, JsonSchema)]
struct Held {
    arguments: Value,
}

/// What a describer answers.
#[derive(Serialize, JsonSchema)]
struct Described {
    summary: String,
}

/// Registers the describer of `function`: `line` makes of the arguments of a held
/// call what a person reads, which is `describe::<F>` for an [`Asks`]. It is marked
/// as one that only reads, without which a gate doesn't call it and says so nowhere.
/// So `line` has to change nothing, and to answer at once. Register it with the
/// client that `function` is registered with.
pub fn register_describer<L, W>(iii: &IIIClient, function: &str, line: L)
where
    L: Fn(Value) -> W + Send + Sync + 'static,
    W: Future<Output = String> + Send + 'static,
{
    let handler = move |held: Held| {
        let line = line(held.arguments);
        async move {
            let summary = shown(&line.await);
            Ok::<_, Error>(Described { summary })
        }
    };
    let what = format!(
        "Describes a call of {function} in one line, for the person who approves it. Changes nothing."
    );
    iii.register_function(
        describer_of(function),
        RegisterFunction::new_async(handler)
            .description(what)
            .metadata(json!({ "internal": true, "read_only": true })),
    );
}

/// Puts into the metadata of `F` what a gate and a guard go by.
pub fn mark<F: Asks>(metadata: &mut Value) {
    mark_as(metadata, F::MARK, F::ID);
}

/// The same for a `function` that calls [`take_yes`] itself. It says that a yes is
/// taken for each call, so only for one that does. It names [`describer_of`] it,
/// which [`register_describer`] makes.
pub fn mark_as(metadata: &mut Value, mark: Mark, function: &str) {
    metadata["on_behalf"] = json!(mark.name());
    metadata["asks_each_time"] = json!(true);
    metadata["approval_describe"] = json!(describer_of(function));
    receipt_key().say(metadata);
}

/// The parts of a call of `F` that take a field they don't know, for a test that
/// there is none: such a field would be left out in silence, and the person would
/// have allowed something else than what is done. A struct wants
/// `#[serde(deny_unknown_fields)]`, also one without fields, and what can be
/// anything (`Value`, a map) has no place there.
pub fn loose_parts<F: Asks>() -> Vec<String> {
    let draft = || SchemaSettings::draft07().into_generator();
    let mut found = Vec::new();
    for root in [
        draft().into_root_schema_for::<F::Act>(),
        draft().into_root_schema_for::<F::Now>(),
    ] {
        let schema = serde_json::to_value(root).expect("a schema is JSON");
        let name = schema["title"].as_str().unwrap_or("a part").to_string();
        find_loose(&schema, &name, &mut found);
    }
    found
}

/// Goes through each place of `schema` that says what a value may be.
fn find_loose(schema: &Value, name: &str, found: &mut Vec<String>) {
    const SAYS: [&str; 6] = ["type", "$ref", "allOf", "anyOf", "oneOf", "enum"];
    let Some(own) = schema.as_object() else {
        // `true`: anything at all.
        found.push(name.to_string());
        return;
    };
    let is_object = match &schema["type"] {
        Value::Array(all) => all.iter().any(|one| one == "object"),
        one => one == "object",
    };
    let takes_all = !SAYS.iter().any(|key| own.contains_key(*key));
    if takes_all || (is_object && schema["additionalProperties"] != false) {
        found.push(name.to_string());
    }
    for group in ["properties", "definitions"] {
        for (name, part) in schema[group].as_object().into_iter().flatten() {
            find_loose(part, name, found);
        }
    }
    for group in ["allOf", "anyOf", "oneOf"] {
        for part in schema[group].as_array().into_iter().flatten() {
            find_loose(part, name, found);
        }
    }
    match &schema["items"] {
        Value::Null if schema["type"] == "array" => found.push(name.to_string()),
        Value::Null => {}
        Value::Array(all) => {
            for part in all {
                find_loose(part, name, found);
            }
        }
        part => find_loose(part, name, found),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Deserialize, JsonSchema)]
    #[serde(deny_unknown_fields)]
    struct Act {
        item: String,
    }

    #[derive(Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
    #[serde(deny_unknown_fields)]
    struct Now {
        price: u64,
        shop: Shop,
    }

    #[derive(Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
    struct Shop {
        name: String,
    }

    #[derive(Clone, Default)]
    struct Order;

    impl Asks for Order {
        const ID: &'static str = "shop::order";
        const MARK: Mark = Mark::Spends;
        const SERVICE: &'static str = "Shop";
        type With = ();
        type Act = Act;
        type Now = Now;
        type Done = ();

        fn wrong(act: &Act, _: &Now) -> Option<Wrong> {
            (act.item == "nothing").then(|| ("nothing", "That is nothing.".into()))
        }
        fn line(act: &Act, now: &Now) -> Option<String> {
            Some(format!("Shop: {} for {}", act.item, now.price))
        }
        async fn look(_: &(), _: &Act) -> Result<Now, Error> {
            unreachable!("nobody allowed anything here")
        }
        async fn act(_: &(), _: Approved<'_, Self>) -> Result<(), Error> {
            unreachable!("nobody allowed anything here")
        }
    }

    fn now(price: u64, name: &str) -> Now {
        let name = name.to_string();
        Now {
            price,
            shop: Shop { name },
        }
    }

    #[test]
    fn a_person_reads_the_line_or_that_it_is_refused() {
        let of = |item: &str| describe::<Order>(json!({ "item": item, "now": now(3, "a") }));
        assert_eq!(of("tea"), "Shop: tea for 3");
        let no = "Shop: refused, whatever you say.";
        assert_eq!(of("nothing"), format!("{no} That is nothing."));
        let long = of(&"tea ".repeat(100));
        assert_eq!(long, format!("{no} {NO_ROOM}"));
        let odd = describe::<Order>(json!({ "item": "tea" }));
        assert_eq!(
            odd,
            format!("{no} It isn't a call that this function takes.")
        );
    }

    #[test]
    fn what_changed_is_named_and_not_said() {
        let act = Act { item: "tea".into() };
        let yes = crate::receipt::a_yes(Order::ID);
        let (read, seen) = (now(3, "SECRET"), now(4, "OTHER"));
        let error = Approved::<Order>::of(yes, &act, &read, &seen);
        let Err(Error::Remote { code, message, .. }) = error.map(|_| ()) else {
            panic!("it was approved");
        };
        assert_eq!(code, NOT_AS_APPROVED);
        assert!(message.contains("now.price, now.shop.name"), "{message}");
        assert!(
            !message.contains("SECRET") && !message.contains("OTHER"),
            "{message}"
        );
        let yes = crate::receipt::a_yes(Order::ID);
        let same = Approved::<Order>::of(yes, &act, &read, &read);
        let (act, now, yes) = same
            .map(Approved::into_parts)
            .unwrap_or_else(|_| panic!("the same"));
        assert_eq!((act.item.as_str(), now.price), ("tea", 3));
        assert_eq!(yes.function(), Order::ID);
    }

    #[test]
    fn a_yes_to_another_function_approves_nothing() {
        let act = Act { item: "tea".into() };
        let yes = crate::receipt::a_yes("shop::close");
        let read = now(3, "a");
        let approved = Approved::<Order>::of(yes, &act, &read, &read);
        assert!(approved.is_err());
    }

    /// Doesn't compile once one of them can be copied, read from data or made of
    /// nothing: then more than one `Fits` is there to choose from.
    #[test]
    fn what_a_yes_makes_comes_from_nowhere_else() {
        trait Fits<Which> {
            fn fits() {}
        }
        impl<T> Fits<()> for T {}
        impl<T: Clone> Fits<u8> for T {}
        impl<T: DeserializeOwned> Fits<u16> for T {}
        impl<T: Default> Fits<u32> for T {}
        <Yes as Fits<_>>::fits();
        <Approved<Order> as Fits<_>>::fits();
    }

    #[test]
    fn a_line_with_what_nobody_sees_is_refused() {
        for odd in [
            "te\u{202e}a",
            "te\u{200b}a",
            "tea\n",
            "te\u{7}a",
            "te\u{e0041}a",
        ] {
            let said = describe::<Order>(json!({ "item": odd, "now": now(3, "a") }));
            assert!(
                said.starts_with("Shop: refused") && !said.contains(odd),
                "{said:?}"
            );
        }
        let fine = describe::<Order>(json!({ "item": "thé 茶", "now": now(3, "a") }));
        assert_eq!(fine, "Shop: thé 茶 for 3");
    }

    #[test]
    fn what_nobody_sees_is_what_the_other_program_counts_as_that() {
        let examples: Value =
            serde_json::from_str(include_str!("../tests/fixtures/unseen.json")).unwrap();
        let runs: Vec<(u32, u32)> = serde_json::from_value(examples["runs"].clone()).unwrap();
        assert!(runs.len() > 20, "{}", runs.len());
        for one in '\0'..=char::MAX {
            let is_there = runs
                .iter()
                .any(|(first, last)| (first..=last).contains(&&u32::from(one)));
            assert_eq!(is_unseen(one), is_there, "{}", one.escape_unicode());
        }
    }

    #[derive(JsonSchema)]
    #[serde(deny_unknown_fields)]
    #[allow(dead_code)]
    struct Odd {
        any: Value,
        /// A schema with words is no bare `true`.
        described: Value,
        map: std::collections::BTreeMap<String, String>,
        empty: Vec<Empty>,
        good: Option<Closed>,
    }

    #[derive(JsonSchema)]
    #[allow(dead_code)]
    struct Empty {}

    #[derive(JsonSchema)]
    #[serde(deny_unknown_fields)]
    #[allow(dead_code)]
    struct Closed {}

    #[test]
    fn a_part_that_takes_any_field_is_found() {
        assert_eq!(loose_parts::<Order>(), ["Shop"]);
        let schema = SchemaSettings::draft07().into_generator();
        let schema = serde_json::to_value(schema.into_root_schema_for::<Odd>()).unwrap();
        let mut found = Vec::new();
        find_loose(&schema, "Odd", &mut found);
        found.sort();
        assert_eq!(found, ["Empty", "any", "described", "map"]);
    }

    #[test]
    #[should_panic(expected = "shop::order::describe is a describer")]
    fn a_describer_is_not_taken_for_the_function() {
        mark_as(&mut json!({}), Mark::Spends, "shop::order::describe");
    }

    #[test]
    fn the_metadata_says_that_it_asks() {
        let mut metadata = json!({ "title": "Order" });
        mark::<Order>(&mut metadata);
        assert_eq!(metadata["title"], "Order");
        assert_eq!(metadata["on_behalf"], "spends");
        assert_eq!(metadata["asks_each_time"], true);
        assert_eq!(metadata["approval_describe"], "shop::order::describe");
        assert_eq!(metadata["receipt_key"], "none");
        let mut same = json!({ "title": "Order" });
        mark_as(&mut same, Order::MARK, Order::ID);
        assert_eq!(same, metadata);
        for (mark, name) in [
            (Mark::Sends, "sends"),
            (Mark::ActsPhysically, "acts_physically"),
            (Mark::Administers, "administers"),
            (Mark::DeletesForGood, "deletes_for_good"),
        ] {
            mark_as(&mut same, mark, "shop::close");
            assert_eq!(same["on_behalf"], name);
        }
        assert_eq!(same["approval_describe"], "shop::close::describe");
    }
}
