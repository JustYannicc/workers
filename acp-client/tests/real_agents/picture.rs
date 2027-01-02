//! Check the image payload in Chat Completions separately from the prompt text.
use serde_json::Value;
#[cfg(test)]
use {super::PIXEL, serde_json::json};

// Grok can re-encode a picture. Text mentioning a data URI, or the tool
// schema describing one, does not show that the user sent an attachment.
pub(super) fn user_picture(body: &Value) -> bool {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let Some(messages) = body["messages"].as_array() else {
        return false;
    };
    let Some(parts) = messages
        .iter()
        .rev()
        .find(|m| m["role"] == "user")
        .and_then(|m| m["content"].as_array())
    else {
        return false;
    };
    parts.iter().any(|part| {
        if part["type"] != "image_url" {
            return false;
        }
        let url = &part["image_url"];
        let Some(data) = url["url"]
            .as_str()
            .or_else(|| url.as_str())
            .and_then(|s| s.strip_prefix("data:image/"))
            .and_then(|s| s.split_once(";base64,"))
            .map(|(_, data)| data)
        else {
            return false;
        };
        STANDARD.decode(data).is_ok_and(|bytes| {
            bytes.starts_with(b"\x89PNG\r\n\x1a\n")
                || bytes.starts_with(b"\xff\xd8\xff")
                || bytes.starts_with(b"GIF8")
                || (bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"))
        })
    })
}

#[test]
fn picture_check_requires_an_image_part_in_the_current_user_message() {
    let uri = format!("data:image/png;base64,{PIXEL}");
    let part = json!({"type":"image_url","image_url":{"url":uri}});
    let user = json!({"role":"user","content":[part]});
    assert!(user_picture(&json!({"messages":[user]})));
    assert!(!user_picture(
        &json!({"messages":[user,{"role":"user","content":[{"type":"text","text":uri}]}]})
    ));
    assert!(!user_picture(
        &json!({"messages":[{"role":"user","content":[{"type":"image_url","image_url":{"url":"data:image/png;base64,YQ=="}}]}]})
    ));
}
