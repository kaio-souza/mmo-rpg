//! Login to the editor of a published game ([E2](../../../docs/editor-live.md)):
//! the game's own accounts and roles. `admin` may do everything,
//! `designer` change content, `moderator` the moderation screens; anyone
//! logged in may read. Sessions live in memory (a restart logs everyone
//! out) behind an `HttpOnly` cookie. Wrong passwords are slowed like the
//! game's: a few per account and per address, then a wait. Every login
//! and refusal is a row in `admin_log`.
//!
//! On the designer's own computer (the editor on 127.0.0.1 without
//! `--login`) there is no login: the user is the computer's, as `admin`.

use axum::extract::{Request, State};
use axum::http::{Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use persistence::Role;
use serde_json::json;
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// A session ends after this long without a request.
const IDLE: Duration = Duration::from_secs(8 * 60 * 60);
/// Wrong passwords allowed per account and per address in `WINDOW`.
const TRIES: usize = 5;
const WINDOW: Duration = Duration::from_secs(15 * 60);
pub const COOKIE: &str = "editor_session";

/// Who sends a request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Who {
    pub account: String,
    pub role: Role,
}

impl Who {
    /// The `admin_log` actor.
    pub fn actor(&self) -> String {
        format!("editor:{}", self.account)
    }

    pub fn may_design(&self) -> bool {
        matches!(self.role, Role::Admin | Role::Designer)
    }

    pub fn may_moderate(&self) -> bool {
        matches!(self.role, Role::Admin | Role::Moderator)
    }
}

pub struct Auth {
    /// `false`: the designer's own computer, no login.
    pub required: bool,
    sessions: Mutex<HashMap<String, (Who, Instant)>>,
    failures: Mutex<HashMap<String, Vec<Instant>>>,
}

impl Auth {
    pub fn new(required: bool) -> Auth {
        Auth {
            required,
            sessions: Mutex::default(),
            failures: Mutex::default(),
        }
    }

    /// The local user, when no login is asked.
    pub fn local() -> Who {
        let user = std::env::var("USER").unwrap_or_else(|_| "local".into());
        Who {
            account: user,
            role: Role::Admin,
        }
    }

    fn session(&self, token: &str) -> Option<Who> {
        let mut s = self.sessions.lock().ok()?;
        let now = Instant::now();
        s.retain(|_, (_, seen)| now.duration_since(*seen) < IDLE);
        let (who, seen) = s.get_mut(token)?;
        *seen = now;
        Some(who.clone())
    }

    /// Too many wrong passwords lately for this key (`account:<name>`,
    /// `ip:<address>`).
    fn blocked(&self, key: &str) -> bool {
        let Ok(mut f) = self.failures.lock() else {
            return true;
        };
        let now = Instant::now();
        let list = f.entry(key.to_owned()).or_default();
        list.retain(|t| now.duration_since(*t) < WINDOW);
        list.len() >= TRIES
    }

    fn failed(&self, keys: &[String]) {
        if let Ok(mut f) = self.failures.lock() {
            for k in keys {
                f.entry(k.clone()).or_default().push(Instant::now());
            }
        }
    }

    /// Checks the account and password against the game's database; a new
    /// session token on success.
    pub async fn login(
        &self,
        repo: &persistence::Repository,
        account: &str,
        password: &str,
        ip: IpAddr,
    ) -> Result<(String, Who), String> {
        let name = account.trim().to_lowercase();
        let keys = [
            format!("account:{name}"),
            format!("ip:{}", persistence::ip_key(ip)),
        ];
        if keys.iter().any(|k| self.blocked(k)) {
            return Err("too many wrong passwords: wait a few minutes".into());
        }
        let row = admin::account_row(repo, &name).await.ok().map(|(_, r)| r);
        let ok = row.as_ref().is_some_and(|r| {
            r.password_hash
                .as_deref()
                .is_some_and(|h| persistence::verify_password(password, h))
        });
        let now = admin::now_unix();
        let log = |action: &str, note: &str| persistence::AdminLogRow {
            id: 0,
            actor: format!("editor:{name}"),
            action: action.into(),
            target: name.clone(),
            args: ip.to_string(),
            note: note.into(),
            created_at: now,
        };
        let Some(row) = row.filter(|_| ok) else {
            self.failed(&keys);
            let _ = repo.log_admin(log("editor_login_failed", "")).await;
            return Err("wrong account or password".into());
        };
        if row.role == Role::Player {
            let _ = repo.log_admin(log("editor_login_failed", "no editor role")).await;
            return Err(
                "this account has no editor role: ask an admin (`admin role <account> designer`)".into(),
            );
        }
        let who = Who {
            account: name.clone(),
            role: row.role,
        };
        let token = new_token()?;
        if let Ok(mut s) = self.sessions.lock() {
            s.insert(token.clone(), (who.clone(), Instant::now()));
        }
        let _ = repo.log_admin(log("editor_login", row.role.as_str())).await;
        Ok((token, who))
    }

    pub fn logout(&self, token: &str) {
        if let Ok(mut s) = self.sessions.lock() {
            s.remove(token);
        }
    }

    /// Who sends `req`: the local user without login, else its session.
    pub fn who(&self, req: &Request) -> Option<Who> {
        if !self.required {
            return Some(Auth::local());
        }
        self.session(&cookie(req)?)
    }
}

fn new_token() -> Result<String, String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| e.to_string())?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// The session cookie of a request.
pub fn cookie(req: &Request) -> Option<String> {
    let header = req.headers().get(header::COOKIE)?.to_str().ok()?;
    header.split(';').find_map(|c| {
        let (k, v) = c.trim().split_once('=')?;
        (k == COOKIE).then(|| v.to_owned())
    })
}

/// What a role may reach. Reading is for everyone logged in; changing
/// content is for designers, moderation for moderators, the economy and
/// the replays (players' moves) for admins and moderators.
pub fn allowed(who: &Who, method: &Method, path: &str) -> bool {
    if who.role == Role::Admin {
        return true;
    }
    let write = method != Method::GET;
    if path.starts_with("/api/admin/economy") {
        return false;
    }
    if path.starts_with("/api/admin/") || path.starts_with("/api/replays") {
        return who.may_moderate();
    }
    // Checking a change writes nothing.
    if !write || path == "/api/check" {
        return true;
    }
    who.may_design()
}

/// Paths open without a session: the page itself and its labels.
fn public(path: &str) -> bool {
    path == "/"
        || path.ends_with(".js")
        || path.ends_with(".css")
        || path.starts_with("/api/ui/")
        || matches!(path, "/api/login" | "/api/logout" | "/api/me")
}

/// Every request: a session where one is needed, the role's reach, and
/// `Who` for the handlers (actor of the logs).
pub async fn guard(State(app): State<crate::Shared>, mut req: Request, next: Next) -> Response {
    let path = req.uri().path().to_owned();
    let who = app.auth.who(&req);
    if let Some(w) = &who {
        if !public(&path) && !allowed(w, req.method(), &path) {
            return (
                StatusCode::FORBIDDEN,
                axum::Json(json!({ "error": format!("your role ({}) may not do this", w.role) })),
            )
                .into_response();
        }
        req.extensions_mut().insert(w.clone());
    } else if !public(&path) {
        return (
            StatusCode::UNAUTHORIZED,
            axum::Json(json!({ "error": "log in first", "login": true })),
        )
            .into_response();
    }
    next.run(req).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn who(role: Role) -> Who {
        Who {
            account: "x".into(),
            role,
        }
    }

    #[test]
    fn each_role_reaches_its_screens() {
        let (d, m, a) = (who(Role::Designer), who(Role::Moderator), who(Role::Admin));
        let post = Method::POST;
        let get = Method::GET;
        assert!(allowed(&d, &post, "/api/save") && !allowed(&m, &post, "/api/save"));
        assert!(allowed(&m, &get, "/api/content"), "everyone reads");
        assert!(allowed(&m, &post, "/api/admin/action") && !allowed(&d, &post, "/api/admin/action"));
        assert!(!allowed(&m, &get, "/api/admin/economy") && allowed(&a, &get, "/api/admin/economy"));
        assert!(allowed(&m, &get, "/api/replays") && !allowed(&d, &get, "/api/replays"));
        assert!(allowed(&m, &post, "/api/check"));
        assert!(allowed(&a, &post, "/api/publish"));
        assert!(public("/api/ui/en") && !public("/api/content"));
    }

    #[test]
    fn wrong_passwords_wait() {
        let a = Auth::new(true);
        let k = ["account:kai".to_owned()];
        for _ in 0..TRIES {
            assert!(!a.blocked(&k[0]));
            a.failed(&k);
        }
        assert!(a.blocked(&k[0]));
    }
}
