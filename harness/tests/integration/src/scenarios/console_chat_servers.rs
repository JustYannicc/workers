//! UI-011 — the servers an agent starts stand in its chat's side panel, end
//! there, and end with the chat.
//!
//! Driven by Playwright (`ade/web/e2e/chat-servers.spec.ts`). The model is
//! scripted; everything after it is real: the agent calls `shell::exec_bg`
//! twice, the harness names the chat on the call, the real `ide` worker runs
//! the commands, and finds them again among the machine's ports. The two
//! programs come with the scenario. Each listens on a port of the system's
//! choice, so that runs beside each other don't meet, and ends by itself after
//! a while, whatever became of the test.

use serde_json::{Value, json};

use super::ScenarioDriver;
use super::dsl::{Generation, Message, Model, Request, Response, Scenario, Send};
use crate::fixtures::ScenarioFixture;

const ID: &str = "UI-011";
const MESSAGE: &str = "Start the till and the printer.";
const REPLY: &str = "Both run.";
const START: &str = "shell::exec_bg";
/// The programs, by the names the worker lists them under.
const PROGRAMS: [&str; 2] = ["till", "printer"];

const SERVER: &str = r#"#!/usr/bin/env python3
import http.server, os, threading

server = http.server.ThreadingHTTPServer(
    ("127.0.0.1", 0), http.server.SimpleHTTPRequestHandler
)
end = threading.Timer(300, os._exit, [0])
end.daemon = True
end.start()
print("listening on", server.server_port, flush=True)
server.serve_forever()
"#;

pub(super) fn scenario() -> ScenarioFixture {
    let request = || {
        Request::new()
            .turn_request()
            // The runtime context names the folder.
            .system_prompt_regex("(?s).+")
            .messages_subset([Message::user(MESSAGE)])
            .tools_subset([])
    };
    let started: Vec<(&str, &str, Value)> = vec![
        ("call-till", START, json!({ "command": PROGRAMS[0] })),
        ("call-printer", START, json!({ "command": PROGRAMS[1] })),
    ];
    let scenario = Scenario::new(
        ID,
        "console-chat-servers",
        "Two servers that an agent starts with shell::exec_bg in the real shell worker are listed \
         in the Console's side panel of its chat; Stop there ends one, and deleting the chat ends \
         the other.",
        ScenarioDriver::Playground,
        Model::scripted("fixture-model"),
    )
    .worker("ide");
    PROGRAMS
        .iter()
        .fold(scenario, |scenario, name| scenario.program(name, SERVER))
        .send(
            Send::message(MESSAGE)
                .idempotency_key("{{run_id}}:ui-011")
                .allow_id(START),
        )
        .generation(
            Generation::new(1)
                .expect(request())
                .respond(Response::function_calls_raw(started, 8, 4)),
        )
        .generation(
            Generation::new(2)
                .expect(request())
                .respond(Response::text(REPLY, 10, 2)),
        )
        // The panel and both ends come after the turn: the playground stays up
        // for the whole Playwright test.
        .scenario_timeout_ms(120_000)
        // Playwright deletes the chat, so its own expectations are the proof:
        // this is what a playground without that has to show.
        .verify(|run| {
            run.expect_assistant_texts([REPLY])?;
            run.expect_no_duplicate_messages()
        })
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_both_programs_in_the_real_worker() {
        let fixture = scenario();
        fixture.validate().unwrap();
        assert_eq!(fixture.driver, ScenarioDriver::Playground);
        assert_eq!(fixture.slug, "console-chat-servers");
        assert_eq!(fixture.extra_workers, ["ide"]);
        let names: Vec<_> = fixture.programs.iter().map(|(name, _)| name).collect();
        assert_eq!(names, PROGRAMS);
        assert_eq!(fixture.script.generations.len(), 2);
        let calls = serde_json::to_string(&fixture.script.generations[0]).unwrap();
        for name in PROGRAMS {
            assert!(calls.contains(&format!("call-{name}")), "{calls}");
        }
    }
}
