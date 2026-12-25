//! Pull requests on their hosts, forks, and addresses that hold a password.

use super::*;

fn pull_request(owner: &str, head: &str) -> Value {
    json!([{
        "number": 5, "title": "Totals", "url": "https://github.com/acme/shop/pull/5",
        "state": "OPEN", "isDraft": true, "headRefOid": head,
        "headRepositoryOwner": { "login": owner },
    }])
}

#[tokio::test]
async fn an_open_pull_request_is_the_answer() {
    let world = World::new();
    git(&world.shop, &["push", "--quiet", "origin", "feat/x"]);
    world.others.github(pull_request("acme", &world.head()));
    write(&world.shop, "a.txt", "two\n");
    let status = world.run(world.request().await).await;
    assert_eq!(status.state, State::Done, "{status:?}");
    assert_eq!(status.open, Some(wire::Opened::Existing));
    let one = status.pull_request.unwrap();
    assert_eq!((one.number, one.state.as_str()), (5, "draft"));
    assert_eq!(world.others.asked("github::pr::create"), [] as [Value; 0]);

    // The branch of the same name in somebody's fork is another one.
    world.others.github(pull_request("stranger", &world.head()));
    assert_eq!(world.next().await.next, Next::Open);
}

/// One that was opened in the same moment is no failure.
#[tokio::test]
async fn a_pull_request_that_appears_meanwhile_is_taken() {
    let world = World::new();
    world.others.github(json!([]));
    let created = Arc::new(Mutex::new(false));
    let is_there = created.clone();
    world.others.on("github::exec", move |_| {
        let list = if *is_there.lock().unwrap() {
            pull_request("acme", "").to_string()
        } else {
            "[]".to_string()
        };
        Ok(json!({ "exit_code": 0, "stdout": list, "stderr": "" }))
    });
    world.others.on("github::pr::create", move |_| {
        *created.lock().unwrap() = true;
        Err(remote_error("invocation_failed", "it already exists"))
    });
    write(&world.shop, "a.txt", "two\n");
    let status = world.run(world.request().await).await;
    assert_eq!(status.state, State::Done, "{status:?}");
    assert_eq!(status.open, Some(wire::Opened::Existing));
}

#[tokio::test]
async fn a_host_that_says_no_is_quoted() {
    let world = World::new();
    world.others.github(json!([]));
    world.others.on("github::pr::create", |_| {
        Err(remote_error("invocation_failed", "Must be a collaborator"))
    });
    write(&world.shop, "a.txt", "two\n");
    let status = world.run(world.request().await).await;
    assert_eq!(status.state, State::Failed);
    assert_eq!(status.done, [Doing::Check, Doing::Commit, Doing::Push]);
    let stop = stop_of(&status);
    assert_eq!(stop.code, StopCode::OpenFailed);
    assert_eq!(
        stop.message,
        "The pull request couldn't be opened: Must be a collaborator"
    );
}

#[tokio::test]
async fn a_fork_is_pushed_to_and_opened_against_the_original() {
    let world = World::new();
    world.others.github(json!([]));
    world.bare("mona/shop");
    let shop = &world.shop;
    git(shop, &["remote", "rename", "origin", "upstream"]);
    git(
        shop,
        &["remote", "add", "origin", "git@github.com:mona/shop.git"],
    );
    git(shop, &["push", "--quiet", "origin", "main"]);
    git(shop, &["remote", "set-head", "origin", "main"]);
    git(shop, &["branch", "--quiet", "-u", "upstream/main"]);
    write(shop, "a.txt", "two\n");
    let next = world.next().await;
    assert_eq!(next.next, Next::CommitPushOpen);
    assert_eq!(next.remote.unwrap().scope.as_deref(), Some("mona/shop"));
    assert_eq!(next.opens_into.unwrap().scope.as_deref(), Some("acme/shop"));
    let status = world.run(world.request().await).await;
    assert_eq!(status.state, State::Done, "{status:?}");
    assert_eq!(world.there("mona/shop", "feat/x"), Some(world.head()));
    assert_eq!(world.there("acme/shop", "feat/x"), None);
    let opened = &world.others.asked("github::pr::create")[0];
    assert_eq!(opened["repo"], "acme/shop");
    assert_eq!(opened["head"], "mona:feat/x");

    // The main branch belongs to the original, and a new one to the fork.
    git(shop, &["switch", "--quiet", "main"]);
    write(shop, "a.txt", "three\n");
    let next = world.next().await;
    assert_eq!(next.remote.unwrap().scope.as_deref(), Some("acme/shop"));
    let mut req = world.request().await;
    req.new_branch = Some("fix/y".to_string());
    req.seen.as_mut().unwrap().address = next.new_branch_address;
    let status = world.run(req).await;
    assert_eq!(status.state, State::Done, "{status:?}");
    assert_eq!(world.there("mona/shop", "fix/y"), Some(world.head()));
    assert_eq!(world.there("acme/shop", "fix/y"), None);
}

#[tokio::test]
async fn a_merge_request_goes_through_the_account_of_that_gitlab() {
    let world = World::new();
    let address = "git@gitlab.example.com:acme/shop.git";
    git(&world.shop, &["remote", "set-url", "origin", address]);
    let account = |name: &str, site: &str, default: bool| {
        json!({
            "account": name, "site": site, "default": default,
            "services": ["gitlab"], "status": "connected",
        })
    };
    let accounts = [
        account("private", "gitlab.com", true),
        account("work", "gitlab.example.com", false),
    ];
    world.others.on("connect::accounts::list", move |_| {
        Ok(json!({ "accounts": accounts }))
    });
    world.others.on("gitlab::mr::list", |_| {
        Ok(json!({ "merge_requests": [], "next_page": null }))
    });
    world.others.on("gitlab::mr::create", |_| {
        Ok(json!({ "iid": 3, "web_url": "https://gitlab.example.com/acme/shop/-/merge_requests/3" }))
    });
    write(&world.shop, "a.txt", "two\n");
    let status = world.run(world.request().await).await;
    assert_eq!(status.state, State::Done, "{status:?}");
    assert_eq!(status.pull_request.unwrap().number, 3);
    assert_eq!(
        world.others.asked("gitlab::mr::create"),
        [json!({
            "account": "work",
            "project": "acme/shop",
            "source_branch": "feat/x",
            "target_branch": "main",
            "title": "Totals with tax",
            "description": "They are right now.",
        })]
    );
}

#[tokio::test]
async fn without_a_worker_for_the_host_its_page_is_given() {
    let world = World::new();
    // No `github` worker runs.
    write(&world.shop, "a.txt", "two\n");
    let status = world.run(world.request().await).await;
    assert_eq!(status.state, State::Done, "{status:?}");
    assert_eq!(status.open, Some(wire::Opened::Unsupported));
    assert_eq!(
        status.open_at.as_deref(),
        Some("https://github.com/acme/shop/compare/main...feat/x?expand=1")
    );

    // A host nobody knows has no page to give.
    let address = "git@git.example.com:acme/shop.git";
    git(&world.shop, &["remote", "set-url", "origin", address]);
    write(&world.shop, "a.txt", "three\n");
    assert_eq!(world.next().await.next, Next::CommitPush);
}

/// Nobody listens at that address, so git fails and repeats it.
#[tokio::test]
async fn a_password_in_an_address_shows_up_nowhere() {
    let world = World::new();
    let address = "http://mona-login:hunter2@127.0.0.1:1/acme/shop.git";
    git(&world.shop, &["remote", "set-url", "origin", address]);
    write(&world.shop, "a.txt", "two\n");
    let next = world.next().await;
    assert_eq!(
        next.remote.as_ref().unwrap().address,
        "http://127.0.0.1:1/acme/shop.git"
    );
    let status = world.run(world.request().await).await;
    assert_eq!(status.state, State::Failed);
    assert_eq!(stop_of(&status).code, StopCode::PushFailed, "{status:?}");
    let mut shown = vec![
        serde_json::to_string(&next).unwrap(),
        serde_json::to_string(&status).unwrap(),
    ];
    shown.extend(world.told.all().iter().map(Value::to_string));
    for text in shown {
        assert!(!text.contains("hunter2"), "{text}");
        assert!(!text.contains("mona-login"), "{text}");
    }
}
