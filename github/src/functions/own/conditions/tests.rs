use serde_json::{Value, json};

use super::*;

fn asks_in(workflow: Value, branch: &str, message: Option<&str>) -> bool {
    let text = serde_yaml_ng::to_string(&workflow).unwrap();
    let workflow: Yaml = serde_yaml_ng::from_str(&text).unwrap();
    picks(&workflow, branch, message, false).is_some()
}

/// Of a step, in a workflow that says nothing else.
fn asks(condition: &str, branch: &str, message: Option<&str>) -> bool {
    let steps = json!([{ "run": "x" }, { "if": condition }]);
    asks_in(
        json!({ "on": "push", "jobs": { "a": { "steps": steps } } }),
        branch,
        message,
    )
}

/// Each form that is known, for a branch that it is not about and for one that
/// it is.
#[test]
fn the_known_forms_ask_when_they_fit() {
    for (condition, fix, release) in [
        ("github.ref == 'refs/heads/main'", false, false),
        ("github.ref == 'refs/heads/release/1'", false, true),
        ("'Release/1' == github.ref_name", false, true),
        (
            "${{ github.event.ref == 'refs/heads/release/1' }}",
            false,
            true,
        ),
        ("github['ref'] == 'refs/heads/release/1'", false, true),
        ("github . ref_name=='release/1'", false, true),
        (
            "github.event.workflow_run.head_branch == 'release/1'",
            false,
            true,
        ),
        ("github.ref != 'refs/heads/release/1'", false, false),
        ("'release/1' != github.ref_name", false, false),
        (
            "github.ref_name == github.event.repository.default_branch",
            false,
            false,
        ),
        (
            "format('refs/heads/{0}', github.event.repository.default_branch) != github.ref",
            false,
            false,
        ),
        ("startsWith(github.ref, 'refs/tags/')", false, false),
        ("!startsWith(github.ref, 'refs/tags/v')", false, false),
        ("startsWith(github.ref, 'refs/heads/')", false, false),
        ("startsWith(github.ref, 'refs/heads/release/')", false, true),
        ("startsWith( github.ref_name , 'rel' )", false, true),
        // `refs/heads/fix/x` begins with it too.
        ("startsWith(github.ref_name, 'r')", true, true),
        ("!startsWith(github.ref_name, 'release/')", false, false),
        // Empty for a push.
        ("!startsWith(github.head_ref, 'release/')", false, false),
        ("github.base_ref == 'release/1'", false, false),
        // Joints from the top down.
        (
            "github.event_name == 'push' && (success() || github.ref_name == 'release/1')",
            false,
            true,
        ),
        ("((github.ref_name == 'release/1'))", false, true),
        // Nothing about the push.
        ("github.event_name == 'release/1'", false, false),
        (
            "github.ref_type == 'tag' && github.actor != 'x'",
            false,
            false,
        ),
        ("success()", false, false),
    ] {
        for (branch, wants) in [("fix/x", fix), ("release/1", release)] {
            let asks = asks(condition, branch, Some("m"));
            assert_eq!(asks, wants, "{condition} for {branch}");
        }
    }
}

#[test]
fn a_known_form_asks_when_the_message_fits() {
    for condition in [
        "contains(github.event.head_commit.message, 'Go (now)')",
        "!contains(github.event.head_commit.message, 'go (now)')",
        "startsWith(github.event.head_commit.message, 'go (now)')",
        "github.event.head_commit.message == 'go (now)'",
        "'go (now)' != github.event.head_commit.message",
    ] {
        for fits in ["GO (now)", "Fix it\n\nGo (now), please"] {
            assert!(asks(condition, "fix/x", Some(fits)), "{condition} {fits}");
        }
        assert!(!asks(condition, "fix/x", Some("Fix it")), "{condition}");
        // Nobody knows what it says.
        assert!(asks(condition, "fix/x", None), "{condition}");
    }
}

/// Each picks one branch or message out, in a way of its own.
#[test]
fn whatever_else_names_the_push_asks() {
    const M: &str = "github.event.head_commit.message";
    let joined = [
        format!("contains({M}, vars.WORD) || contains({M}, 'nope')"),
        format!("contains({M}, 'nope') || {M} == 'fix it'"),
        format!("startsWith({M}, format('Release {{0}}', vars.V))"),
    ];
    for condition in joined.iter().map(String::as_str).chain([
        "endsWith(github.ref, github.event.repository.default_branch)",
        "contains(github.ref, github.event.repository.default_branch)",
        "startsWith(github.ref_name, github.event.repository.default_branch)",
        "fromJSON('{\"release/1\":\"prod\"}')[github.ref_name] == 'prod'",
        "contains(toJSON(github.event.head_commit), 'deploy')",
        "contains(github.event.commits.*.message, 'deploy')",
        "contains(toJSON(github), 'deploy')",
        "contains(github.event, 'deploy')",
        "github.event[matrix.x] == 'refs/heads/release/1'",
        "github.ref == vars.DEPLOY",
        "github.event_name == 'push' && github.ref == vars.DEPLOY",
        "github.ref == format('refs/heads/{0}', vars.DEPLOY)",
        "github.ref_protected",
        "contains(github.workflow_ref, 'release')",
        "github.event.workflow_run.display_title == 'deploy'",
        // Its opposite, from above.
        "!(github.ref != 'refs/heads/release/1')",
        "(github.ref != 'refs/heads/release/1') == false",
        "(github.ref != 'refs/heads/release/1' && 'a' || 'b') == 'b'",
        "contains('false', github.ref != 'refs/heads/release/1')",
        "format('{0}', github.ref_name != 'release/1') == 'false'",
        "github.ref != 'refs/heads/release/1' == false",
        "github.ref_name != 'release/1' > 0",
        // Not to be read.
        "github.ref != 'refs/heads/release/1",
        "${{ github.ref != 'x' }} && ${{ github.ref != 'y' }}",
        "github.ref. != 'x'",
    ]) {
        assert!(asks(condition, "fix/x", Some("Fix it")), "{condition}");
    }
    let deep = |many: usize| {
        let (open, shut) = ("(".repeat(many), ")".repeat(many));
        format!("{open}github.ref != 'x'{shut}")
    };
    assert!(!asks(&deep(20), "fix/x", None));
    assert!(asks(&deep(50_000), "fix/x", None));
}

/// Those of iii-hq/workers and of the project this was built for: an ordinary
/// branch has to stay ordinary.
#[test]
fn ordinary_ci_does_not_ask() {
    for condition in [
        "${{ !cancelled() && github.ref == 'refs/heads/main' }}",
        "github.event.workflow_run.conclusion == 'success' && github.event.workflow_run.event == 'push' && github.event.workflow_run.head_branch == 'main' && github.event.workflow_run.head_repository.full_name == github.repository",
        "github.event_name == 'pull_request' && github.event.pull_request.head.repo.full_name == github.repository && !startsWith(github.head_ref, 'eval/') && needs.discover.outputs.workers != '[]'",
        "github.event_name == 'push' && startsWith(github.ref, 'refs/tags/')",
        "contains(needs.discover.outputs.rust, '\"ide\"') || steps.plan.outputs.action == 'stage'",
        "always() && env.WRAPPER == 'sccache'",
        "!contains(github.event.head_commit.message, '[skip ci]')",
    ] {
        let workflow = json!({
            "on": "push",
            "concurrency": { "group": "${{ github.ref }}" },
            "env": { "WRAPPER": "sccache", "BASE": "${{ github.base_ref }}", "REF": "${{ github.ref }}" },
            "jobs": { "discover": {
                "if": condition,
                "environment": "npm",
                "uses": "./.github/workflows/b.yml",
                "outputs": {
                    "rust": "${{ steps.find.outputs.rust }}",
                    "workers": "${{ steps.find.outputs.workers }}"
                },
                "steps": [{ "run": "echo ${{ github.ref_name }}" }]
            } }
        });
        assert!(!asks_in(workflow, "fix/x", Some("Fix it")), "{condition}");
    }
}

#[test]
fn a_value_that_a_condition_names_is_followed() {
    let with = |condition: &str, env: Value, outputs: Value| {
        let workflow = json!({
            "on": "push",
            "env": env,
            "jobs": {
                "a": { "env": { "B": "x" }, "outputs": outputs, "steps": [{ "run": "x" }] },
                "b": { "if": condition, "steps": [{ "env": { "B": "y" }, "run": "x" }] }
            }
        });
        asks_in(workflow, "fix/x", Some("Fix it"))
    };
    let none = json!({});
    let a = |value: &str| json!({ "A": value, "C": "x" });
    let about = "x-${{ github.ref_name }}";
    for (condition, env, outputs, wants) in [
        (
            "env.A == 'npm'",
            a("${{ fromJSON('{\"a\":{\"b\":\"npm\"}}').a.b }}"),
            none.clone(),
            false,
        ),
        // By its name, in any case, and only that one.
        ("env.a == 'x-prod'", a(about), none.clone(), true),
        ("env['A'] == 'x-prod'", a(about), none.clone(), true),
        (
            "env['my.b'] == 'x'",
            json!({ "my.b": about }),
            none.clone(),
            true,
        ),
        // The end of it is after the text.
        (
            "env.A == 'prod'",
            a("${{ fromJSON('{\"release/1\":{\"e\":\"prod\"}}')[github.ref_name].e }}"),
            none.clone(),
            true,
        ),
        (
            "needs.a.outputs.a == 'prod'",
            none.clone(),
            a("${{ fromJSON('{\"release/1\":{\"e\":\"prod\"}}')[github.ref_name].e }}"),
            true,
        ),
        (
            "env.A == 'x'",
            a("${{ '}} ${{ github.sha }}"),
            none.clone(),
            true,
        ),
        ("env.C == 'x'", a(about), none.clone(), false),
        ("env.A == 'x'", a("github.ref_name"), none.clone(), false),
        ("needs.a.outputs.a == 'y'", none.clone(), a(about), true),
        ("needs.a.outputs.c == 'y'", none.clone(), a(about), false),
        ("needs.a.result == 'success'", none.clone(), a(about), false),
        // One of several of that name is enough.
        ("env.B == 'x'", json!({ "B": about }), none.clone(), true),
        // Through others.
        (
            "needs.a.outputs.d == 'y'",
            a(about),
            json!({ "D": "${{ env.A }}" }),
            true,
        ),
        // The name can't be read: any of them.
        ("env[matrix.x] == 'x'", a(about), none.clone(), true),
        ("contains(toJSON(env), 'x')", a(about), none.clone(), true),
        (
            "contains(needs.*.outputs.*, 'x')",
            none.clone(),
            a(about),
            true,
        ),
        ("contains(toJSON(needs), 'x')", none.clone(), a(about), true),
        (
            "contains(toJSON(steps.x.outputs), 'x')",
            none.clone(),
            a(about),
            true,
        ),
        ("contains(toJSON(env), 'x')", a("x"), none.clone(), false),
        (
            "env.Z == 'x'",
            json!("${{ fromJSON(github.ref_name) }}"),
            none.clone(),
            true,
        ),
        // In a circle nobody finds an end. A step ends it: its script says it.
        (
            "env.A == 'x'",
            json!({ "A": "${{ env.D }}", "D": "${{ env.A }}" }),
            none.clone(),
            true,
        ),
        (
            "needs.a.outputs.a == 'x'",
            none.clone(),
            a("${{ steps.s.outputs.a }}"),
            false,
        ),
    ] {
        let said = format!("{condition} {env} {outputs}");
        assert_eq!(with(condition, env, outputs), wants, "{said}");
    }
}

/// A name about the push asks wherever it stands, but for a few places.
#[test]
fn a_place_that_decides_something_counts() {
    let about = "x-${{ github.ref_name }}";
    let job = |more: Value| {
        let mut job = json!({ "runs-on": "ubuntu-latest" });
        job.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        json!({ "on": "push", "jobs": { "a": job } })
    };
    let step = |step: Value| job(json!({ "steps": [step] }));
    let input = json!({ "e": { "type": "string", "default": about } });
    for loud in [
        job(json!({ "environment": about })),
        job(json!({ "environment": { "name": about } })),
        // The end of it is after the text.
        job(
            json!({ "environment": "${{ fromJSON('{\"release/1\":{\"e\":\"prod\"}}')[github.ref_name].e }}" }),
        ),
        job(json!({ "environment": "${{ 'x }}" })),
        job(json!({ "uses": "./.github/workflows/b.yml", "with": { "e": about } })),
        job(json!({ "uses": "./.github/workflows/b.yml", "with": { "env": about } })),
        job(json!({ "uses": "./.github/workflows/b.yml", "secrets": { "K": about } })),
        job(json!({ "strategy": { "matrix": { "e": [about] } } })),
        // Names that somebody chose.
        job(json!({ "strategy": { "matrix": { "name": [about], "run": "x" } } })),
        job(json!({ "strategy": { "matrix": { "include": [{ "env": about }] } } })),
        job(json!({ "runs-on": about })),
        job(json!({ "container": { "image": about } })),
        job(json!({ "services": { "env": { "image": about } } })),
        job(json!({ "continue-on-error": about })),
        json!({ "on": { "workflow_call": { "inputs": input } }, "jobs": {} }),
        // Through a value.
        json!({
            "on": "push", "env": { "A": about },
            "jobs": { "a": { "environment": "${{ env.A }}" } }
        }),
        job(json!({ "runs-on": "${{ toJSON(job) }}" })),
        job(json!({ "runs-on": "${{ job.workflow_ref }}" })),
        job(json!({ "runs-on": "${{ github.event.workflow_run.pull_requests[0].number }}" })),
        job(json!({ "uses": "acme/ci/.github/workflows/deploy.yml@v1" })),
    ] {
        assert!(asks_in(loud.clone(), "fix/x", Some("Fix it")), "{loud}");
    }
    for quiet in [
        job(json!({ "environment": "npm" })),
        job(json!({ "environment": "github.ref_name" })),
        // All of it is one text and two names.
        job(json!({ "environment": "${{ fromJSON('{\"a\":{\"b\":\"npm\"}}').a.b }}" })),
        job(json!({ "environment": { "name": "npm", "url": about } })),
        job(json!({ "name": about, "concurrency": { "group": about } })),
        job(json!({ "env": { "A": about }, "outputs": { "a": about } })),
        job(json!({ "container": { "image": "x", "env": { "A": about } } })),
        job(json!({ "services": { "db": { "image": "x", "env": { "A": about } } } })),
        job(json!({ "uses": "./.github/workflows/b.yml", "with": { "e": "${{ github.sha }}" } })),
        step(json!({ "name": about, "run": about, "working-directory": about })),
        step(json!({ "uses": "actions/checkout@v5", "with": { "ref": about } })),
        step(json!({ "run": "x", "env": { "A": about } })),
        json!({ "on": "push", "name": "x", "run-name": about, "concurrency": about, "jobs": {} }),
    ] {
        assert!(!asks_in(quiet.clone(), "fix/x", Some("Fix it")), "{quiet}");
    }
}

/// `created` is true for a new branch, and never for a commit to one.
#[test]
fn a_new_branch_is_told_from_a_commit() {
    for condition in [
        "github.event.created",
        "github.event.created == true",
        "github.event.before == '0000000000000000000000000000000000000000'",
        "github.event.base_ref == 'refs/heads/main'",
        "contains(github.event.compare, 'release')",
    ] {
        let steps = json!([{ "run": "x", "if": condition }]);
        let text = json!({ "on": "push", "jobs": { "a": { "steps": steps } } }).to_string();
        let workflow: Yaml = serde_yaml_ng::from_str(&text).unwrap();
        let asks = |is_new| picks(&workflow, "fix/x", Some("m"), is_new).is_some();
        assert!(asks(true) && !asks(false), "{condition}");
    }
}

/// GitHub may take some of them for the same as others.
#[test]
fn other_letters_are_not_known_to_differ() {
    const M: &str = "github.event.head_commit.message";
    let main = "github.ref == 'refs/heads/main'";
    let odd = "github.ref == 'refs/heads/\u{17f}hop'";
    let skip = format!("!contains({M}, '[skip ci]')");
    let odd_skip = format!("!contains({M}, '\u{17f}kip')");
    let starts = "startsWith(github.ref_name, 'v')";
    for (condition, branch, message, wants) in [
        (main, "fix/x", "Fix it", false),
        (main, "f\u{ef}x", "Fix it", true),
        (odd, "fix/x", "Fix it", true),
        (
            "github.ref != 'refs/heads/\u{17f}hop'",
            "fix/x",
            "Fix it",
            false,
        ),
        (starts, "fix/x", "Fix it", false),
        (starts, "f\u{ef}x", "Fix it", true),
        (skip.as_str(), "fix/x", "Fix it", false),
        (skip.as_str(), "fix/x", "Gr\u{fc}ezi", true),
        (odd_skip.as_str(), "fix/x", "Fix it", true),
        // The Kelvin sign is a k in small letters.
        (skip.as_str(), "fix/x", "[s\u{212a}ip ci]", true),
        (skip.as_str(), "fix/x", "\u{212a}", true),
        // It is about the comparison, and not about the condition.
        (
            "github.actor == '\u{17f}'",
            "f\u{ef}x",
            "Gr\u{fc}ezi",
            false,
        ),
    ] {
        let asks = asks(condition, branch, Some(message));
        assert_eq!(asks, wants, "{condition} {branch} {message}");
    }
}

/// GitHub takes an expression for the key of an `env` or a `matrix` too.
#[test]
fn a_key_can_name_the_push() {
    let asks = |env: Value, job: Value| {
        let workflow = json!({ "on": "push", "env": env, "jobs": { "a": job } });
        asks_in(workflow, "release/1", Some("Fix it"))
    };
    let named = json!({ "${{ github.ref_name }}": "yes" });
    let inserted = json!({
        "${{ insert }}": "${{ fromJSON(github.ref_name == 'release/1' && '{\"D\":\"1\"}' || '{}') }}"
    });
    let matrix = json!({
        "environment": "${{ matrix.e }}",
        "strategy": { "matrix": {
            "${{ github.ref_name == 'release/1' && 'e' || 'x' }}": ["prod"]
        } }
    });
    assert!(asks(inserted, json!({ "if": "env.D == '1'" })));
    assert!(asks(named, json!({ "if": "env['release/1'] == 'yes'" })));
    assert!(asks(json!({}), matrix));
    // One that says nothing about the push, and that nobody uses.
    let quiet = json!({ "${{ github.sha }}": "yes" });
    assert!(!asks(quiet, json!({ "runs-on": "ubuntu-latest" })));
}

#[test]
fn a_workflow_of_the_same_repository_is_read_itself() {
    for (uses, is_quiet) in [
        ("./.github/workflows/b.yml", true),
        ("$/.github/workflows/b.yml", true),
        ("$/x/../.github/workflows/b.yml", true),
        ("mira/tools/.github/workflows/b.yml@v1", false),
        ("./../x/.github/workflows/b.yml", false),
    ] {
        let flow = format!("on: push\njobs: {{ a: {{ uses: {uses} }} }}");
        let flow = serde_yaml_ng::from_str(&flow).unwrap();
        let why = picks(&flow, "fix/it", Some("Fix it"), false);
        assert_eq!(why.is_none(), is_quiet, "{uses}: {why:?}");
    }
}
