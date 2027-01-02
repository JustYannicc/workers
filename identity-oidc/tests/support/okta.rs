//! A made-up Okta, by the rules in its documentation. It is stricter than the
//! other stand-in where Okta is, and its switches are what an admin there can
//! set or what its documentation leaves open. Nobody has held it against a real
//! one yet.
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use reqwest::Url;
use rsa::traits::PublicKeyParts;
use rsa::{Pkcs1v15Sign, RsaPrivateKey};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;
use tokio::net::TcpListener;

use super::{CLIENT, b64, fields, now, request};

/// Not configurable there.
pub const LASTS: u64 = 3600;
/// With more groups than this in the claim "the request fails".
pub const MOST_GROUPS: usize = 100;

/// Both kinds of authorization server sign with their own issuer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Server {
    /// The issuer is the domain alone, its endpoints are under `/oauth2/v1`.
    Org,
    /// The issuer is `/oauth2/default`, and the endpoints are below it.
    Custom,
}

/// What an admin set for the app, and who signs in.
pub struct App {
    pub groups: Vec<String>,
    /// The ID token has a groups claim. It doesn't by itself.
    pub groups_claim: bool,
    /// Also in a renewed one. The documentation doesn't say; somebody at Okta's
    /// forum saw it go missing in 2022:
    /// <https://devforum.okta.com/t/id-token-doesnt-include-groups-when-refreshing/21415>
    pub groups_when_renewed: bool,
    /// A renewed ID token has the nonce of the sign-in. OpenID Connect allows both.
    pub nonce_when_renewed: bool,
    /// How long its tokens last. An hour there ([`LASTS`]); less, so that a test
    /// sees a renewal.
    pub lasts: u64,
    /// The key it signs with, and those it lists.
    pub signs_with: usize,
    pub lists: Vec<usize>,
    /// By their code: what the address to sign in at asked for.
    begun: HashMap<String, HashMap<String, String>>,
    /// By the renewal token that counts now: the scopes and the nonce.
    grants: HashMap<String, (String, String)>,
    given: usize,
}

pub struct Okta {
    pub server: Server,
    pub issuer: String,
    pub app: Arc<Mutex<App>>,
    /// How often its description was fetched.
    pub asked: Arc<AtomicUsize>,
}

/// Made on first use: no key is in the repository.
fn key(number: usize) -> &'static RsaPrivateKey {
    static KEYS: [OnceLock<RsaPrivateKey>; 2] = [OnceLock::new(), OnceLock::new()];
    KEYS[number].get_or_init(|| RsaPrivateKey::new(&mut rsa::rand_core::OsRng, 2048).unwrap())
}

/// Its headers have no `typ`.
pub fn sign(number: usize, claims: &Value) -> String {
    let header = json!({ "kid": format!("okta-{number}"), "alg": "RS256" });
    let signed = format!("{}.{}", b64(header.to_string()), b64(claims.to_string()));
    let digest = Sha256::digest(signed.as_bytes());
    let signature = key(number).sign(Pkcs1v15Sign::new::<Sha256>(), &digest);
    format!("{signed}.{}", b64(signature.unwrap()))
}

fn listed(number: usize) -> Value {
    let key = key(number);
    json!({
        "kty": "RSA", "alg": "RS256", "use": "sig", "kid": format!("okta-{number}"),
        "n": b64(key.n().to_bytes_be()), "e": b64(key.e().to_bytes_be()),
    })
}

impl App {
    fn id_token(
        &self,
        (server, issuer): (Server, &str),
        (scopes, nonce): (&str, &str),
        renewed: bool,
    ) -> Result<Value, &'static str> {
        let has = |scope: &str| scopes.split(' ').any(|asked| asked == scope);
        let mut claims = json!({
            "ver": 1, "jti": format!("ID.{}", self.given), "iss": issuer, "aud": CLIENT,
            "sub": "00uADA", "iat": now(), "exp": now() + self.lasts,
            "auth_time": now(), "amr": ["pwd"], "idp": "00oMADEUP", "at_hash": "made-up",
        });
        if !renewed || self.nonce_when_renewed {
            claims["nonce"] = json!(nonce);
        }
        if has("profile") {
            claims["name"] = json!("Ada");
            claims["preferred_username"] = json!("ada@example.com");
        }
        // The org server wants the scope too. At the other one the claim is set
        // to "always".
        let asked = server == Server::Custom || has("groups");
        if self.groups_claim && asked && (!renewed || self.groups_when_renewed) {
            if self.groups.len() > MOST_GROUPS {
                return Err("too_many_groups");
            }
            // Nobody gets an empty list.
            if !self.groups.is_empty() {
                claims["groups"] = json!(self.groups);
            }
        }
        Ok(claims)
    }

    /// What the token endpoint gives for a sign-in or a renewal. A renewal token
    /// counts once.
    fn give(
        &mut self,
        at: (Server, &str),
        (scopes, nonce): (&str, &str),
        renewed: bool,
    ) -> Result<Value, &'static str> {
        if scopes.split(' ').all(|scope| scope != "openid") {
            return Err("invalid_scope");
        }
        let claims = self.id_token(at, (scopes, nonce), renewed)?;
        self.given += 1;
        let mut answer = json!({
            "token_type": "Bearer", "expires_in": self.lasts, "scope": scopes,
            "access_token": format!("access-{}", self.given),
            "id_token": sign(self.signs_with, &claims),
        });
        if scopes.split(' ').any(|scope| scope == "offline_access") {
            let next = format!("refresh-{}", self.given);
            self.grants
                .insert(next.clone(), (scopes.to_owned(), nonce.to_owned()));
            answer["refresh_token"] = json!(next);
        }
        Ok(answer)
    }

    fn answer(
        &mut self,
        at: (Server, &str),
        asked: &HashMap<String, String>,
    ) -> Result<Value, &'static str> {
        let field = |name: &str| asked.get(name).map(String::as_str).unwrap_or_default();
        if field("client_id") != CLIENT {
            return Err("invalid_client");
        }
        match field("grant_type") {
            "authorization_code" => {
                let begun = self.begun.remove(field("code")).ok_or("invalid_grant")?;
                if b64(Sha256::digest(field("code_verifier"))) != begun["code_challenge"]
                    || field("redirect_uri") != begun["redirect_uri"]
                {
                    return Err("invalid_grant");
                }
                self.give(at, (&begun["scope"], &begun["nonce"]), false)
            }
            "refresh_token" => {
                let old = field("refresh_token");
                let (granted, nonce) = self.grants.get(old).cloned().ok_or("invalid_grant")?;
                // Without `scope` it is what was granted (RFC 6749, section 6).
                let scopes = match field("scope") {
                    "" => granted.clone(),
                    asked => asked.to_owned(),
                };
                let more = |scope: &str| granted.split(' ').all(|one| one != scope);
                if scopes.split(' ').any(more) {
                    return Err("invalid_scope");
                }
                let answer = self.give(at, (&scopes, &nonce), true)?;
                self.grants.remove(old);
                Ok(answer)
            }
            _ => Err("unsupported_grant_type"),
        }
    }
}

impl Okta {
    /// Ada is in `ops` and `staff`, and the claim is set up.
    pub async fn start(server: Server) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let domain = format!("http://{}", listener.local_addr().unwrap());
        let (issuer, endpoints) = match server {
            Server::Org => (domain.clone(), format!("{domain}/oauth2/v1")),
            Server::Custom => (
                format!("{domain}/oauth2/default"),
                format!("{domain}/oauth2/default/v1"),
            ),
        };
        let app = Arc::new(Mutex::new(App {
            groups: vec!["ops".into(), "staff".into()],
            groups_claim: true,
            groups_when_renewed: true,
            nonce_when_renewed: false,
            lasts: LASTS,
            signs_with: 0,
            lists: vec![0],
            begun: HashMap::new(),
            grants: HashMap::new(),
            given: 0,
        }));
        let okta = Self {
            server,
            issuer: issuer.clone(),
            app: app.clone(),
            asked: Arc::default(),
        };
        let asked = okta.asked.clone();
        tokio::spawn(async move {
            let path_of = |address: String| address.replace(&domain, "");
            let description = path_of(format!("{issuer}/.well-known/openid-configuration"));
            let (keys, token) = (
                path_of(format!("{endpoints}/keys")),
                path_of(format!("{endpoints}/token")),
            );
            while let Ok((mut stream, _)) = listener.accept().await {
                let (path, sent) = request(&mut stream).await;
                let (status, body) = if path == description {
                    asked.fetch_add(1, Ordering::SeqCst);
                    (
                        "200 OK",
                        json!({
                            "issuer": issuer,
                            "authorization_endpoint": format!("{endpoints}/authorize"),
                            "token_endpoint": format!("{endpoints}/token"),
                            "jwks_uri": format!("{endpoints}/keys"),
                            "response_types_supported": ["code", "id_token", "code id_token"],
                            "subject_types_supported": ["public"],
                            "id_token_signing_alg_values_supported": ["RS256"],
                            "code_challenge_methods_supported": ["S256"],
                            "token_endpoint_auth_methods_supported": [
                                "client_secret_basic", "client_secret_post", "none"
                            ],
                        }),
                    )
                } else if path == keys {
                    let lists = app.lock().unwrap().lists.clone();
                    let keys: Vec<Value> = lists.into_iter().map(listed).collect();
                    ("200 OK", json!({ "keys": keys }))
                } else if path == token {
                    let answer = app
                        .lock()
                        .unwrap()
                        .answer((server, &issuer), &fields(&sent));
                    match answer {
                        Ok(answer) => ("200 OK", answer),
                        Err(error) => ("400 Bad Request", json!({ "error": error })),
                    }
                } else {
                    ("404 Not Found", json!({}))
                };
                let body = body.to_string();
                let length = body.len();
                let answer = format!(
                    "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {length}\r\nconnection: close\r\n\r\n{body}"
                );
                let _ = stream.write_all(answer.as_bytes()).await;
            }
        });
        okta
    }

    pub fn set(&self, change: impl FnOnce(&mut App)) {
        change(&mut self.app.lock().unwrap());
    }

    /// The scopes a sign-in asks for here. A custom server knows no `groups`.
    pub fn scopes(&self) -> &'static str {
        match self.server {
            Server::Org => "openid profile offline_access groups",
            Server::Custom => "openid profile offline_access",
        }
    }

    /// The tokens of a sign-in, without the browser.
    pub fn signed_in(&self, scopes: &str, nonce: &str) -> Result<Value, &'static str> {
        let mut app = self.app.lock().unwrap();
        app.give((self.server, &self.issuer), (scopes, nonce), false)
    }

    /// The tokens of the next renewal.
    pub fn renewed(&self, tokens: &Value) -> Result<Value, &'static str> {
        let refresh = tokens["refresh_token"].as_str().unwrap().to_owned();
        let asked = HashMap::from([
            ("client_id".to_owned(), CLIENT.to_owned()),
            ("grant_type".to_owned(), "refresh_token".to_owned()),
            ("refresh_token".to_owned(), refresh),
        ]);
        let mut app = self.app.lock().unwrap();
        app.answer((self.server, &self.issuer), &asked)
    }

    /// Signs Ada in at `address`, and answers where her browser goes next.
    pub fn sign_in(&self, address: &str) -> Url {
        let address = Url::parse(address).unwrap();
        assert!(address.path().ends_with("/v1/authorize"), "{address}");
        let asked = fields(address.query().unwrap());
        assert_eq!(asked["response_type"], "code");
        assert_eq!(asked["client_id"], CLIENT);
        assert_eq!(asked["code_challenge_method"], "S256");
        let mut back = Url::parse(&asked["redirect_uri"]).unwrap();
        // A custom server has no `groups` scope until an admin adds one.
        let unknown =
            self.server == Server::Custom && asked["scope"].split(' ').any(|s| s == "groups");
        if unknown {
            back.query_pairs_mut()
                .append_pair("state", &asked["state"])
                .append_pair("error", "invalid_scope");
            return back;
        }
        let code = asked["code_challenge"].clone();
        back.query_pairs_mut()
            .append_pair("state", &asked["state"])
            .append_pair("code", &code);
        self.app.lock().unwrap().begun.insert(code, asked);
        back
    }

    pub fn settings(&self) -> Value {
        json!({ "issuer": self.issuer, "client_id": CLIENT, "allowed_groups": ["ops"] })
    }
}
