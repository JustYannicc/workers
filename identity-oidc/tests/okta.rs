//! `identity-oidc::verify` with a made-up Okta: both of its issuers, the groups
//! it puts into a token and leaves out, renewals, and its keys.
mod support;

use std::time::Duration;

use identity_oidc::config::{OidcConfig, Rules};
use identity_oidc::error::codes;
use identity_oidc::functions::{Account, verify};
use identity_oidc::provider::Provider;
use identity_oidc::ties::Ties;
use identity_oidc::token;
use serde_json::{Value, json};
use support::okta::{LASTS, MOST_GROUPS, Okta, Server, sign};
use support::{CLIENT, SERVER, machine, now, shown};
use tempfile::TempDir;

const BOTH: [Server; 2] = [Server::Org, Server::Custom];

struct Team {
    okta: Okta,
    rules: Rules,
    keys: Provider,
    ties: Ties,
    _data: TempDir,
}

fn id(tokens: &Value) -> &str {
    tokens["id_token"].as_str().unwrap()
}

impl Team {
    async fn new(server: Server) -> Self {
        let okta = Okta::start(server).await;
        let config = OidcConfig::from_json(&okta.settings()).unwrap();
        let data = tempfile::tempdir().unwrap();
        Self {
            rules: config.rules().unwrap(),
            keys: Provider::with_pause(Duration::ZERO).unwrap(),
            ties: Ties::new(data.path().join("ties.json")),
            _data: data,
            okta,
        }
    }

    fn sign_in(&self) -> Value {
        self.okta
            .signed_in(self.okta.scopes(), &machine().1)
            .unwrap()
    }

    async fn come(&self, first: &str, newest: &str) -> Result<Account, &'static str> {
        let text = shown(first, newest, SERVER);
        let got = verify(&self.rules, &self.keys, &self.ties, &text, SERVER).await;
        got.map_err(|error| error.code)
    }
}

#[tokio::test]
async fn both_issuers_let_a_person_in_for_the_whole_hour_and_after_renewals() {
    for server in BOTH {
        for nonce_when_renewed in [false, true] {
            let team = Team::new(server).await;
            team.okta
                .set(|app| app.nonce_when_renewed = nonce_when_renewed);
            let before = now();
            let first = team.sign_in();
            let ada = team.come(id(&first), id(&first)).await.unwrap();
            // Their login there is an email address.
            assert_eq!((&*ada.subject, &*ada.handle), ("00uADA", "ada"));
            // What a machine shows counts for minutes. The token behind it has
            // the whole hour: the default of `max_token_age_s` cuts nothing off.
            let (keys, _) = team.keys.keys(&team.rules.issuer, false).await.unwrap();
            let checked = token::check(id(&first), &keys, &team.rules, &machine().1);
            let ends = checked.ok().unwrap().expires_at;
            assert!(ends.timestamp() as u64 >= before + LASTS, "cut short");

            let mut newest = first.clone();
            for _ in 0..2 {
                let old = newest;
                newest = team.okta.renewed(&old).unwrap();
                let again = team.come(id(&first), id(&newest)).await.unwrap();
                assert_eq!(again.subject, ada.subject, "{server:?}");
                // Each renewal token counts once.
                assert_eq!(team.okta.renewed(&old), Err("invalid_grant"));
            }
        }
    }
}

#[tokio::test]
async fn without_the_groups_claim_nobody_comes_in() {
    for server in BOTH {
        let team = Team::new(server).await;
        team.okta.set(|app| app.groups_claim = false);
        let first = team.sign_in();
        let got = team.come(id(&first), id(&first)).await;
        assert_eq!(got, Err(codes::NOT_A_MEMBER), "{server:?}");
    }
    // At the org server the claim alone isn't enough.
    let team = Team::new(Server::Org).await;
    let scopes = "openid profile offline_access";
    let first = team.okta.signed_in(scopes, &machine().1).unwrap();
    let got = team.come(id(&first), id(&first)).await;
    assert_eq!(got, Err(codes::NOT_A_MEMBER));
}

/// The groups of the sign-in don't stand in for those a renewed token leaves
/// out: the person may have been taken out of them since.
#[tokio::test]
async fn groups_that_go_missing_at_a_renewal_end_it_until_the_next_sign_in() {
    for server in BOTH {
        let team = Team::new(server).await;
        team.okta.set(|app| app.groups_when_renewed = false);
        let first = team.sign_in();
        team.come(id(&first), id(&first)).await.unwrap();
        let newest = team.okta.renewed(&first).unwrap();
        let got = team.come(id(&first), id(&newest)).await;
        assert_eq!(got, Err(codes::NOT_A_MEMBER), "{server:?}");
        let again = team.sign_in();
        team.come(id(&again), id(&again)).await.unwrap();
    }
}

#[tokio::test]
async fn who_is_taken_out_of_the_group_is_out_with_the_next_token() {
    let team = Team::new(Server::Custom).await;
    let first = team.sign_in();
    team.come(id(&first), id(&first)).await.unwrap();
    for groups in [vec!["staff".to_owned()], Vec::new()] {
        team.okta.set(|app| app.groups = groups.clone());
        let newest = team.okta.renewed(&team.sign_in()).unwrap();
        let got = team.come(id(&first), id(&newest)).await;
        assert_eq!(got, Err(codes::NOT_A_MEMBER), "{groups:?}");
    }
}

#[tokio::test]
async fn a_hundred_groups_fit_and_one_more_gets_no_token() {
    let team = Team::new(Server::Org).await;
    let many = |count: usize| {
        let others = (1..count).map(|n| format!("Example Company - Department {n:03} - Members"));
        others.chain(["ops".to_owned()]).collect::<Vec<_>>()
    };
    team.okta.set(|app| app.groups = many(MOST_GROUPS));
    let first = team.sign_in();
    team.come(id(&first), id(&first)).await.unwrap();
    team.okta.set(|app| app.groups = many(MOST_GROUPS + 1));
    assert_eq!(team.okta.renewed(&first), Err("too_many_groups"));
    // The request failed, so the renewal token still counts.
    team.okta.set(|app| app.groups = many(1));
    team.okta.renewed(&first).unwrap();
}

/// Okta changes its keys by itself, and lists the next one before it signs
/// with it.
#[tokio::test]
async fn a_new_key_is_found_and_the_old_one_may_go() {
    let team = Team::new(Server::Custom).await;
    let first = team.sign_in();
    team.come(id(&first), id(&first)).await.unwrap();
    for (signs_with, lists) in [(1, vec![0, 1]), (1, vec![1])] {
        team.okta.set(|app| {
            app.signs_with = signs_with;
            app.lists = lists;
        });
        let newest = team.okta.renewed(&team.sign_in()).unwrap();
        team.come(id(&first), id(&newest)).await.unwrap();
    }
}

#[tokio::test]
async fn neither_an_access_token_nor_the_other_issuers_token_signs_anybody_in() {
    let team = Team::new(Server::Custom).await;
    let first = team.sign_in();
    team.come(id(&first), id(&first)).await.unwrap();
    let claims = |issuer: &str, changes: Value| {
        let mut claims = json!({
            "ver": 1, "iss": issuer, "aud": CLIENT, "sub": "00uADA",
            "iat": now(), "exp": now() + LASTS, "groups": ["ops"],
        });
        let changes = changes.as_object().unwrap().clone();
        claims.as_object_mut().unwrap().extend(changes);
        claims
    };
    let good = claims(&team.okta.issuer, json!({}));
    team.come(id(&first), &sign(0, &good)).await.unwrap();
    // An admin can give a custom server any audience, also the client's id.
    let access = json!({ "cid": CLIENT, "uid": "00uADA", "scp": ["openid"], "sub": "00uADA" });
    let org = team.okta.issuer.replace("/oauth2/default", "");
    for (what, claims) in [
        ("an access token", claims(&team.okta.issuer, access)),
        ("the org server's", claims(&org, json!({}))),
    ] {
        let got = team.come(id(&first), &sign(0, &claims)).await;
        assert_eq!(got, Err(codes::NOT_A_MEMBER), "{what}");
    }
}
