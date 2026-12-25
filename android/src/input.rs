//! What a command types on Android: lines for the emulator's own shell, run by
//! its `input` program. Everything is decided here, so it can be tested without
//! an emulator.
//!
//! `input` moves one finger, and types what a US keyboard has.

use serde_json::{Value, json};

/// One `input text` at a time, so that a long text can be stopped.
const TEXT_CHUNK: usize = 40;

const CTRL: u32 = 113;
const ALT: u32 = 57;
const SHIFT: u32 = 59;

/// The shell line for a command, or `None` when there is nothing to do.
pub fn line(cmd: &Value) -> Result<Option<String>, String> {
    let phase = cmd["phase"].as_str().unwrap_or_default();
    match cmd["op"].as_str() {
        Some("touch") => {
            if cmd.get("x2").is_some() {
                return Err("two fingers don't work on Android yet".into());
            }
            let action = match phase {
                "down" => "DOWN",
                "move" => "MOVE",
                "up" => "UP",
                _ => return Err("phase must be down, move or up".into()),
            };
            let at = |axis: &str| cmd[axis].as_f64().unwrap_or(0.0).max(0.0).round() as i64;
            Ok(Some(format!(
                "input motionevent {action} {} {}",
                at("x"),
                at("y")
            )))
        }
        // `input` presses and lets go at once.
        Some("button") if phase == "up" => Ok(None),
        Some("button") => {
            let name = cmd["button"].as_str().unwrap_or_default();
            let code = button(name).ok_or_else(|| {
                format!(
                    "unknown button '{name}': home, back, recents, lock, volume_up or volume_down"
                )
            })?;
            let long = if cmd["long"] == true {
                "--longpress "
            } else {
                ""
            };
            Ok(Some(format!("input keyevent {long}{code}")))
        }
        Some("keys") => {
            let codes: Vec<String> = cmd["codes"]
                .as_array()
                .into_iter()
                .flatten()
                .map(Value::to_string)
                .collect();
            let how = if codes.len() > 1 {
                "keycombination"
            } else {
                "keyevent"
            };
            Ok(Some(format!("input {how} {}", codes.join(" "))))
        }
        Some("text") => {
            let text = cmd["text"].as_str().unwrap_or_default();
            Ok(Some(format!("input text {}", quoted(&escaped(text)))))
        }
        _ => Err("unknown command".into()),
    }
}

fn button(name: &str) -> Option<u32> {
    Some(match name {
        "home" => 3,
        "back" => 4,
        "recents" => 187,
        "lock" => 26,
        "volume_up" => 24,
        "volume_down" => 25,
        _ => return None,
    })
}

/// One word for the shell, whatever is in it.
pub fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// `input text` reads `%s` as a space, and has no way to say `%s` itself:
/// [`text`] never puts the two into one command.
fn escaped(text: &str) -> String {
    text.replace(' ', "%s")
}

/// The commands that type `text`: Enter and Tab as keys, the rest in pieces.
pub fn text(text: &str) -> Result<Vec<Value>, String> {
    let mut out = Vec::new();
    let mut piece = String::new();
    let flush = |piece: &mut String, out: &mut Vec<Value>| {
        if !piece.is_empty() {
            out.push(json!({ "op": "text", "text": std::mem::take(piece) }));
        }
    };
    for (i, c) in text.chars().enumerate() {
        match c {
            '\n' | '\t' => {
                flush(&mut piece, &mut out);
                out.push(json!({ "op": "keys", "codes": [if c == '\n' { 66 } else { 61 }] }));
            }
            ' '..='~' => {
                if piece.len() >= TEXT_CHUNK || (c == 's' && piece.ends_with('%')) {
                    flush(&mut piece, &mut out);
                }
                piece.push(c);
            }
            _ => {
                return Err(format!(
                    "character {} is not on a US keyboard, and Android can't be typed anything \
                     else yet; nothing was typed",
                    i + 1
                ));
            }
        }
    }
    flush(&mut piece, &mut out);
    Ok(out)
}

/// The command for one key or a chord (`["cmd", "a"]`).
pub fn chord(keys: &[String]) -> Result<Value, String> {
    if keys.is_empty() {
        return Err("keys is empty".into());
    }
    let mut codes = Vec::new();
    for (i, name) in keys.iter().enumerate() {
        let (code, shift) =
            key_code(name).ok_or_else(|| format!("keys[{i}] is no key name, letter or digit"))?;
        if shift && !codes.contains(&SHIFT) {
            codes.push(SHIFT);
        }
        codes.push(code);
    }
    Ok(json!({ "op": "keys", "codes": codes }))
}

/// Android's code of a key, and whether it needs Shift. Android has no Command
/// key: what is Command on a Mac is Control there.
fn key_code(name: &str) -> Option<(u32, bool)> {
    let named = match name.to_ascii_lowercase().as_str() {
        "enter" | "return" => 66,
        "escape" | "esc" => 111,
        "backspace" => 67,
        "tab" => 61,
        "space" | " " => 62,
        "delete" => 112,
        "up" | "arrowup" => 19,
        "down" | "arrowdown" => 20,
        "left" | "arrowleft" => 21,
        "right" | "arrowright" => 22,
        "home" => 122,
        "end" => 123,
        "pageup" => 92,
        "pagedown" => 93,
        "cmd" | "command" | "meta" | "ctrl" | "control" => CTRL,
        "alt" | "option" => ALT,
        "shift" => SHIFT,
        _ => 0,
    };
    if named != 0 {
        return Some((named, false));
    }
    let mut chars = name.chars();
    let (c, None) = (chars.next()?, chars.next()) else {
        return None;
    };
    Some(match c {
        'a'..='z' => (29 + (c as u32 - 'a' as u32), false),
        'A'..='Z' => (29 + (c as u32 - 'A' as u32), true),
        '0'..='9' => (7 + (c as u32 - '0' as u32), false),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(cmds: &[Value]) -> Vec<String> {
        cmds.iter().map(|c| line(c).unwrap().unwrap()).collect()
    }

    #[test]
    fn a_touch_is_one_finger_at_a_whole_pixel() {
        let touch = json!({ "op": "touch", "phase": "down", "x": 10.6, "y": -3.0 });
        assert_eq!(
            line(&touch).unwrap().unwrap(),
            "input motionevent DOWN 11 0"
        );
        let two = json!({ "op": "touch", "phase": "down", "x": 1, "y": 1, "x2": 2, "y2": 2 });
        assert!(line(&two).unwrap_err().contains("two fingers"));
        assert!(line(&json!({ "op": "touch", "phase": "hover" })).is_err());
    }

    #[test]
    fn a_button_is_pressed_once_however_it_is_held() {
        let press = |phase: &str| json!({ "op": "button", "button": "back", "phase": phase });
        assert_eq!(line(&press("down")).unwrap().unwrap(), "input keyevent 4");
        assert_eq!(line(&press("up")).unwrap(), None);
        assert!(line(&json!({ "op": "button", "button": "siri", "phase": "down" })).is_err());
    }

    #[test]
    fn text_is_one_word_for_the_shell() {
        assert_eq!(
            lines(&text("it's $HOME; `x`").unwrap()),
            [r"input text 'it'\''s%s$HOME;%s`x`'"]
        );
        assert_eq!(
            lines(&text("a\n\tb").unwrap()),
            [
                "input text 'a'",
                "input keyevent 66",
                "input keyevent 61",
                "input text 'b'"
            ]
        );
    }

    #[test]
    fn a_percent_sign_before_an_s_stays_one() {
        assert_eq!(
            lines(&text("100%sure").unwrap()),
            ["input text '100%'", "input text 'sure'"]
        );
        assert_eq!(lines(&text("5% s").unwrap()), ["input text '5%%ss'"]);
    }

    #[test]
    fn a_long_text_comes_in_pieces_that_make_it_up() {
        let long = "abcdefghij".repeat(10);
        let cmds = text(&long).unwrap();
        assert_eq!(cmds.len(), 3);
        let whole: String = cmds.iter().map(|c| c["text"].as_str().unwrap()).collect();
        assert_eq!(whole, long);
    }

    #[test]
    fn what_can_t_be_typed_is_refused_before_anything_is() {
        let error = text("olá").unwrap_err();
        assert!(
            error.contains("character 3") && !error.contains('á'),
            "{error}"
        );
        assert!(text("").unwrap().is_empty());
    }

    #[test]
    fn chords_are_pressed_together() {
        let keys = |keys: &[&str]| {
            let keys: Vec<String> = keys.iter().map(|k| k.to_string()).collect();
            chord(&keys).map(|cmd| line(&cmd).unwrap().unwrap())
        };
        assert_eq!(keys(&["enter"]).unwrap(), "input keyevent 66");
        assert_eq!(keys(&["cmd", "a"]).unwrap(), "input keycombination 113 29");
        assert_eq!(keys(&["Z"]).unwrap(), "input keycombination 59 54");
        assert!(keys(&["cmd", "nokey"]).unwrap_err().contains("keys[1]"));
        assert!(keys(&[]).is_err());
    }
}
