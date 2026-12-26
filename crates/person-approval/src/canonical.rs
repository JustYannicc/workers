//! JSON in one form only, so that two programs that hold the same call make the
//! same digest of it. The gate's form is the one that counts: numbers as
//! `serde_json` reads them. It is the form of `person-approval`'s `canonical.ts`
//! (github.com/JustYannicc/iii-workers) for all that JavaScript writes itself.
//! The two part where a number was written as JavaScript never does, `1e17`, or is
//! a whole one that JavaScript can't hold, above 2^53. A difference refuses a call
//! that a person allowed, and never lets one through.

use serde_json::{Number, Value};
use sha2::{Digest, Sha256};

/// What the engine adds to every call it delivers. Nobody allowed that.
const OF_THE_ENGINE: &str = "_caller_worker_id";
/// Up to here every whole number is one in JavaScript too.
const WHOLE_UP_TO: f64 = 9_007_199_254_740_992.0;
/// A number with more digits before its point than this has an exponent.
const PLAIN_DIGITS: i32 = 16;
/// And one whose first digit is further behind the point than this.
const SMALLEST_PLAIN: i32 = -5;

/// Keys in the order of their bytes, no space anywhere, and each number in the
/// one way there is to write it.
pub(crate) fn canonical_json(value: &Value) -> String {
    match value {
        Value::Array(all) => {
            let all: Vec<String> = all.iter().map(canonical_json).collect();
            format!("[{}]", all.join(","))
        }
        Value::Object(fields) => {
            let mut fields: Vec<_> = fields.iter().collect();
            fields.sort_by_key(|(name, _)| name.as_bytes());
            let fields: Vec<String> = fields
                .into_iter()
                .map(|(name, value)| format!("{}:{}", text(name), canonical_json(value)))
                .collect();
            format!("{{{}}}", fields.join(","))
        }
        Value::Number(one) => number(one),
        Value::String(one) => text(one),
        Value::Bool(_) | Value::Null => value.to_string(),
    }
}

/// The call without what the engine put beside it.
pub(crate) fn arguments(given: &Value) -> Value {
    let mut given = given.clone();
    if let Some(fields) = given.as_object_mut() {
        fields.remove(OF_THE_ENGINE);
    }
    given
}

/// `sha256:` and the digest of the call, in hexadecimal.
pub(crate) fn digest(given: &Value) -> String {
    let form = canonical_json(&arguments(given));
    format!("sha256:{}", hex::encode(Sha256::digest(form)))
}

fn text(one: &str) -> String {
    Value::from(one).to_string()
}

fn number(one: &Number) -> String {
    match one.as_f64() {
        Some(value) if one.is_f64() => {
            if value.fract() == 0.0 && value.abs() <= WHOLE_UP_TO {
                // `2.0` is 2, and `-0.0` is 0.
                format!("{}", value as i64)
            } else {
                float(value)
            }
        }
        _ => one.to_string(),
    }
}

/// The fewest digits that read back as the same number, in a layout that is
/// written out here: what `to_string` does is up to the library.
fn float(value: f64) -> String {
    let shortest = format!("{:e}", value.abs());
    let (mantissa, power) = shortest.split_once('e').unwrap_or((&shortest, "0"));
    let digits = mantissa.replace('.', "");
    // How many of the digits are before the point.
    let before = power.parse::<i32>().unwrap_or_default() + 1;
    let count = digits.len() as i32;
    let sign = if value < 0.0 { "-" } else { "" };
    let zeros = |n: i32| "0".repeat(n.unsigned_abs() as usize);
    if (count..=PLAIN_DIGITS).contains(&before) {
        return format!("{sign}{digits}{}.0", zeros(before - count));
    }
    if (1..=PLAIN_DIGITS).contains(&before) {
        let (whole, rest) = digits.split_at(before as usize);
        return format!("{sign}{whole}.{rest}");
    }
    if before > SMALLEST_PLAIN && before <= 0 {
        return format!("{sign}0.{}{digits}", zeros(before));
    }
    let (first, rest) = digits.split_at(1);
    let point = if rest.is_empty() { "" } else { "." };
    format!("{sign}{first}{point}{rest}e{:+}", before - 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Made with `person-approval` itself: `about` in the file says how.
    fn examples() -> Value {
        serde_json::from_str(include_str!("../tests/fixtures/receipts.json")).unwrap()
    }

    #[test]
    fn each_example_has_the_form_and_the_digest_of_the_other_program() {
        let examples = examples();
        let all = examples["forms"].as_array().unwrap();
        assert!(all.len() >= 40, "{}", all.len());
        for one in all {
            let sent = one["sent"].as_str().unwrap();
            let given: Value = serde_json::from_str(sent).unwrap();
            assert_eq!(canonical_json(&given), one["form"], "{sent}");
            assert_eq!(digest(&given), one["digest"], "{sent}");
        }
    }

    /// What JavaScript would not write, or can't hold: there the form follows
    /// `serde_json`, and what the other program makes of it is beside it.
    #[test]
    fn where_the_two_forms_part() {
        let examples = examples();
        let here = [
            r#"{"n":1e+17}"#,
            r#"{"n":9007199254740993}"#,
            r#"{"n":9007199254740994.0}"#,
            r#"{"n":18446744073709551615}"#,
        ];
        let all = examples["apart"].as_array().unwrap();
        assert_eq!(all.len(), here.len());
        for (one, here) in all.iter().zip(here) {
            let given: Value = serde_json::from_str(one["sent"].as_str().unwrap()).unwrap();
            assert_eq!(canonical_json(&given), here);
            assert_ne!(one["there"], here, "the two agree by now");
        }
    }

    #[test]
    fn what_the_engine_adds_is_left_out_and_only_there() {
        let of = |text: &str| digest(&serde_json::from_str(text).unwrap());
        let plain = of(r#"{"a":1,"b":{"c":2}}"#);
        assert_eq!(
            of(r#"{"b":{"c":2},"_caller_worker_id":"w","a":1.0}"#),
            plain
        );
        assert_ne!(of(r#"{"a":1,"b":{"c":2,"_caller_worker_id":"w"}}"#), plain);
        assert_ne!(of(r#"{"a":1,"b":{"c":null}}"#), of(r#"{"a":1,"b":{}}"#));
    }
}
