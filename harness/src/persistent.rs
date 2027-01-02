//! Persistent belongs to one generation loop. Its opening timestamp has to
//! survive steering, model notices and compaction, even when the opening
//! message itself has left the model's window.
use crate::types::turn::TurnRecord;
use serde_json::{Value, json};

fn persistent(slice: &Value) -> bool {
    slice
        .get("reasoning_effort")
        .and_then(Value::as_str)
        .map(str::trim)
        == Some("persistent")
}

pub(crate) fn generation_options(record: &TurnRecord) -> Option<Value> {
    let mut options = serde_json::to_value(record.options.provider_options.as_ref()?).ok()?;
    for slice in options
        .as_object_mut()?
        .values_mut()
        .filter(|s| persistent(s))
    {
        // Explicit null prevents picking up a later notice on an older record.
        slice["turn_started_at_ms"] = json!(record.opening_timestamp);
    }
    Some(options)
}

pub(crate) fn for_side_request(slice: &mut Value) {
    if persistent(slice)
        && let Some(fields) = slice.as_object_mut()
    {
        fields.remove("reasoning_effort");
        fields.remove("turn_started_at_ms");
    }
}

pub(crate) fn for_summary(mut options: Value) -> Value {
    if let Some(all) = options.as_object_mut() {
        all.values_mut().for_each(for_side_request);
    }
    options
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_summary_keeps_the_account_and_a_step_keeps_the_opening_time() {
        let mut turn: TurnRecord = serde_json::from_value(json!({
            "turn_id":"t", "session_id":"s", "status":"running", "step":0,
            "turn_count":0, "depth":0, "created_at":20, "updated_at":20,
            "opening_timestamp":10,
            "options":{"model":"m","max_turns":5,"provider_options":{
                "p":{"reasoning_effort":"persistent","account":"work"},
                "q":{"reasoning_effort":"high"}
            }}
        }))
        .unwrap();
        let first = generation_options(&turn).unwrap();
        turn.step += 1;
        turn.written_at = Some(30);
        assert_eq!(generation_options(&turn).unwrap(), first);
        assert_eq!(first["p"]["turn_started_at_ms"], 10);
        assert_eq!(
            for_summary(first),
            json!({"p":{"account":"work"},"q":{"reasoning_effort":"high"}})
        );
    }
}
