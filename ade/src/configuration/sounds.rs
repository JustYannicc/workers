use super::{IIIClient, Value, date_time::register_preferences, json};

/// The page reads the same list, so a sound has one line for both.
const LIST: &str = include_str!("../../web/src/lib/sounds.json");

fn entries() -> Vec<Value> {
    let list: Vec<Value> = serde_json::from_str(LIST).expect("sounds.json is a list");
    list.iter()
        .map(|sound| {
            // `null` is "nobody has chosen": the page then uses the default.
            let mut values = sound["values"].as_array().cloned().unwrap_or_default();
            values.push(Value::Null);
            json!({
                "id": sound["id"],
                "name": sound["name"],
                "description": format!(
                    "{} Set in Settings, General, Sounds.",
                    sound["description"].as_str().unwrap_or_default()
                ),
                "initial_value": null,
                "metadata": { "iii_console": "sounds" },
                "schema": {
                    "type": ["string", "null"],
                    "enum": values,
                    "default": null
                }
            })
        })
        .collect()
}

pub async fn register_sounds(iii: &IIIClient) -> Result<(), String> {
    register_preferences(iii, "sounds", entries()).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sound_has_an_entry_that_nobody_has_chosen_yet() {
        let entries = entries();
        assert_eq!(entries[0]["id"], "console-sounds");
        assert!(entries.len() > 1);
        for entry in &entries {
            let id = entry["id"].as_str().unwrap();
            assert!(id.starts_with("console-sounds"), "{id}");
            assert!(!entry["name"].as_str().unwrap().is_empty());
            assert!(entry["initial_value"].is_null());
            assert_eq!(entry["schema"]["enum"], json!(["on", "off", null]));
            assert_eq!(entry["metadata"]["iii_console"], "sounds");
        }
    }
}
