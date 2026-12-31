//! Local development sign-in (`--dev-sign-in`), for `corvid serve` and a
//! built server alike.
//!
//! A provider with no credentials is replaced by a page at `/auth/dev`
//! where the developer types a name, ticks roles the `identity` block
//! declares, and is signed in with the session a real sign-in gives
//! (proposal "Local development sign-in").
//!
//! The page signs anyone in as any role, so it exists only where it
//! cannot reach production: the flag is the one way to turn it on, the
//! server refuses to start with it unless it listens on this computer
//! only ([`refusal`]), the page answers only requests addressed to this
//! computer ([`addressed_here`]), and what it creates is kept apart from
//! real sign-ins: in memory, or with a data directory in a file only a
//! server started with the flag opens (`AuthContext::from_identity`).
//!
//! Each server reads the request's parts and turns the answer into its
//! response; the decisions are here, once, so the two cannot drift.

use std::borrow::Cow;
use std::net::SocketAddr;

use crate::{AuthActor, TenantSource};

use super::answers::{self, issue_session, now_ms, SignInAnswer, SignInBody};
use super::context::AuthContext;

/// Where the page is served.
pub const DEV_SIGN_IN_PATH: &str = "/auth/dev";

/// How a built server tells its runners that it was started with
/// `--dev-sign-in`. The server sets it from its own command line, and
/// takes it away when the flag was not given, so a value left in the
/// environment never turns the page on.
pub const DEV_SIGN_IN_ENV: &str = "CORVID_DEV_SIGN_IN_RUN";

/// Whether this run serves a server started with `--dev-sign-in`, as its
/// server says through [`DEV_SIGN_IN_ENV`].
pub fn asked_by_the_server() -> bool {
    std::env::var(DEV_SIGN_IN_ENV).ok().as_deref() == Some("1")
}

/// The warning a server prints as it starts with `--dev-sign-in`,
/// listening on `bound`, without the server's name.
pub fn warning(bound: &str, store: Option<&std::path::Path>) -> String {
    format!(
        "WARNING: development sign-in is on. Anyone who can open http://{bound}{DEV_SIGN_IN_PATH} is signed in as any role; {}.",
        kept_where(store)
    )
}

/// `GET /auth/{provider}/login`, with `next`, the page to return to once
/// signed in. Under `--dev-sign-in`, a provider with no credentials is
/// the development sign-in page, so an app's own sign-in link works.
pub fn login(ctx: &AuthContext, provider: &str, next: Option<&str>) -> SignInAnswer {
    if ctx.dev_sign_in.as_ref().is_some_and(|dev| dev.providers.iter().any(|name| name == provider)) {
        return answers::remembering_return(ctx, SignInAnswer::redirect(DEV_SIGN_IN_PATH), next);
    }
    answers::remembering_return(ctx, answers::login(ctx, provider), next)
}

/// The tenant a local user is in when the program takes it from an
/// invitation and the page was given none.
const DEFAULT_DEV_TENANT: &str = "dev";

/// Where the users made on the page and their sessions are kept, as the
/// start-up warning and the page both say it. `store` is the file the
/// server opened for them (`DevSignIn::store`), or `None` for a server
/// with no data directory. It used to read "kept in memory only" and
/// "nothing it creates is stored" in both cases, to a developer whose
/// development users had survived a restart.
pub fn kept_where(store: Option<&std::path::Path>) -> String {
    match store {
        Some(file) => format!(
            "the users and sessions it makes are kept in {} and survive a restart; only a server started with --dev-sign-in reads that file",
            file.display()
        ),
        None => "the users and sessions it makes are kept in memory only and end when this server stops (set CORVID_SERVE_DATA_DIR to keep them)".to_string(),
    }
}

/// Why `--dev-sign-in` cannot be used with this listen address and
/// public URL, or `None` when the server is reachable from this computer
/// only.
///
/// `listen` may be a name (`CORVID_HOST=my-laptop`). One that is not
/// `localhost` is refused: which address it stands for is the network's to
/// say. It was once let through unread, and the page answered other
/// machines.
pub fn refusal(listen: &str, public_url: Option<&str>) -> Option<String> {
    let here = match listen.parse::<SocketAddr>() {
        Ok(addr) => addr.ip().is_loopback(),
        Err(_) => is_this_computer(listen),
    };
    if !here {
        return Some(format!(
            "`--dev-sign-in` signs anyone in as any role, so it runs only on an address of this computer (127.0.0.1 or [::1]); `{listen}` can be reached from other machines"
        ));
    }
    let public_url = public_url.map(str::trim).filter(|url| !url.is_empty())?;
    let host = public_url.split_once("://").map_or(public_url, |(_, rest)| rest);
    (!is_this_computer(host)).then(|| {
        format!(
            "`--dev-sign-in` signs anyone in as any role, so it cannot be used with `CORVID_PUBLIC_URL={public_url}`, which names another host"
        )
    })
}

/// Whether `host` (a `Host` header, or what follows the scheme of a URL)
/// names this computer.
pub fn is_this_computer(host: &str) -> bool {
    let host = host.split(['/', '?']).next().unwrap_or("");
    let name = match host.strip_prefix('[') {
        Some(rest) => rest.split(']').next().unwrap_or(""),
        None => host.rsplit_once(':').map_or(host, |(name, _)| name),
    };
    name.eq_ignore_ascii_case("localhost") || name.parse::<std::net::IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

/// Whether a request with this `Host` and `Origin` was addressed to this
/// computer by a page of this computer. Another website open in the
/// developer's browser, and a DNS name pointed at loopback, are refused
/// here.
pub fn addressed_here(host: Option<&str>, origin: Option<&str>) -> bool {
    if !host.is_some_and(is_this_computer) {
        return false;
    }
    match origin {
        None => true,
        Some(origin) => origin.split_once("://").is_some_and(|(_, host)| is_this_computer(host)),
    }
}

fn not_served() -> SignInAnswer {
    SignInAnswer { status: 404, location: None, set_cookies: Vec::new(), body: SignInBody::Text(Cow::Borrowed("not found")) }
}

fn refused(reason: impl Into<Cow<'static, str>>) -> SignInAnswer {
    SignInAnswer { status: 400, location: None, set_cookies: Vec::new(), body: SignInBody::Text(reason.into()) }
}

/// A name or tenant typed on the page: short, and plain enough to be an
/// identifier in a log line and an actor id.
fn plain_name(value: &str) -> bool {
    !value.is_empty() && value.len() <= 40 && value.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// `GET /auth/dev`: the page, for a request with this `Host` and
/// `Origin`. Reached with `next`, it keeps the page to return to once
/// signed in, as a provider's login does.
pub fn page(ctx: &AuthContext, next: Option<&str>, host: Option<&str>, origin: Option<&str>) -> SignInAnswer {
    let Some(dev) = ctx.dev_sign_in.as_ref().filter(|_| addressed_here(host, origin)) else {
        return not_served();
    };
    let kept = escaped(&kept_where(dev.kept_after_stop()));
    let mut roles: Vec<&String> = ctx.role_permissions.keys().collect();
    roles.sort();
    let mut role_rows = String::new();
    for role in roles {
        let permissions = ctx.role_permissions[role].join(", ");
        role_rows.push_str(&format!(
            "<label><input type=\"checkbox\" name=\"role\" value=\"{role}\"> {role} <small>{permissions}</small></label>",
            role = escaped(role),
            permissions = escaped(&permissions),
        ));
    }
    if role_rows.is_empty() {
        role_rows.push_str("<p><small>This program declares no roles.</small></p>");
    }
    let tenant = match &ctx.tenant {
        TenantSource::Fixed(id) => format!("<p>Tenant: <code>{}</code></p>", escaped(id)),
        TenantSource::FromInvitation => format!(
            "<label>Tenant <input name=\"tenant\" value=\"{DEFAULT_DEV_TENANT}\" required></label>"
        ),
        TenantSource::Claim { allowlist, .. } => {
            let options: String = allowlist.iter().map(|id| format!("<option>{}</option>", escaped(id))).collect();
            format!("<label>Tenant <select name=\"tenant\">{options}</select></label>")
        }
    };
    let main = format!(
        "<h1>Development sign-in</h1>\
<p><strong>This page signs you in as anyone, with any role. It is served only by a server started with <code>--dev-sign-in</code>, and only on this computer.</strong> Apart from real sign-ins, {kept}.</p>\
<form method=\"post\" action=\"{DEV_SIGN_IN_PATH}\">\
<label>Name <input name=\"name\" value=\"dev\" required maxlength=\"40\" pattern=\"[A-Za-z0-9_.\\-]+\" autofocus></label>\
<fieldset><legend>Roles</legend>{role_rows}</fieldset>{tenant}\
<p><button type=\"submit\">Sign in</button></p></form>\
<p><small>Sign in under another name to be a second person, for example to review an approval you asked for.</small></p>"
    );
    let page = crate::page_look::built_in_page("Development sign-in", &main);
    SignInAnswer {
        status: 200,
        location: None,
        set_cookies: answers::return_cookie_for(ctx, next).into_iter().collect(),
        body: SignInBody::Html(page),
    }
}

/// What `POST /auth/dev` answered, and, when someone was signed in, the
/// line the server logs about it, for the server to say under its own
/// name.
pub struct DevSignedIn {
    pub answer: SignInAnswer,
    pub said: Option<String>,
}

/// `POST /auth/dev` with these posted `fields`: make the named local
/// user, give it exactly the ticked roles, and sign it in with the
/// session a provider sign-in gives. `cookie` is the request's `Cookie`
/// header, for the page to return to.
pub fn sign_in(ctx: &AuthContext, host: Option<&str>, origin: Option<&str>, cookie: Option<&str>, fields: &[(String, String)]) -> DevSignedIn {
    let answered = |answer| DevSignedIn { answer, said: None };
    if ctx.dev_sign_in.is_none() || !addressed_here(host, origin) {
        return answered(not_served());
    }
    let field = |name: &str| fields.iter().find(|(key, _)| key == name).map(|(_, value)| value.trim());
    let Some(name) = field("name").filter(|name| plain_name(name)) else {
        return answered(refused("a name of letters, digits, `_`, `-` or `.`, at most 40 long"));
    };
    let roles: Vec<&str> = fields.iter().filter(|(key, _)| key == "role").map(|(_, role)| role.as_str()).collect();
    if let Some(unknown) = roles.iter().find(|role| !ctx.role_permissions.contains_key(**role)) {
        return answered(refused(format!("`{unknown}` is not a role this program declares")));
    }
    let tenant = match &ctx.tenant {
        TenantSource::Fixed(id) => id.clone(),
        TenantSource::FromInvitation => match field("tenant").filter(|tenant| !tenant.is_empty()) {
            None => DEFAULT_DEV_TENANT.to_string(),
            Some(tenant) if plain_name(tenant) => tenant.to_string(),
            Some(_) => return answered(refused("a tenant of letters, digits, `_`, `-` or `.`, at most 40 long")),
        },
        TenantSource::Claim { allowlist, .. } => match field("tenant").filter(|tenant| allowlist.iter().any(|allowed| allowed == tenant)) {
            Some(tenant) => tenant.to_string(),
            None => return answered(refused("a tenant this program's `allow` list names")),
        },
    };

    let at = now_ms();
    let actor_id = format!("dev:{name}");
    let signed_in = (|| {
        ctx.auth.upsert_actor(AuthActor {
            id: actor_id.clone(),
            tenant_id: tenant.clone(),
            display_name: name.to_string(),
            actor_kind: "user".to_string(),
            auth_method: "dev".to_string(),
            assurance_level: "aal1".to_string(),
            role_fingerprint: String::new(),
            permission_fingerprint: String::new(),
            created_ms: 0,
            updated_ms: 0,
        })?;
        // The roles ticked are the roles held: what the same name held
        // before and is not ticked now is taken away.
        for held in ctx.auth.actor_roles(&actor_id)? {
            if !roles.contains(&held.as_str()) {
                ctx.auth.revoke_actor_role(&actor_id, &held, at)?;
            }
        }
        for role in &roles {
            ctx.auth.grant_actor_role(&actor_id, role, at)?;
        }
        Ok::<_, crate::RuntimeError>(())
    })()
    .map_err(|error| error.to_string())
    .and_then(|()| issue_session(ctx, &actor_id, &tenant, at));
    match signed_in {
        Ok(session) => DevSignedIn {
            answer: answers::signed_in(ctx, &session, cookie),
            said: Some(format!("development sign-in: `{name}` in tenant `{tenant}` with roles [{}]", roles.join(", "))),
        },
        Err(error) => answered(SignInAnswer {
            status: 500,
            location: None,
            set_cookies: Vec::new(),
            body: SignInBody::Text(Cow::Owned(format!("development sign-in failed: {error}"))),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_address_of_this_computer_is_accepted() {
        assert_eq!(refusal("127.0.0.1:8080", None), None);
        assert_eq!(refusal("[::1]:8080", None), None);
        assert_eq!(refusal("127.0.0.1:8080", Some("http://localhost:8080")), None);
        assert_eq!(refusal("127.0.0.1:8080", Some("  ")), None);
        assert!(refusal("0.0.0.0:8080", None).unwrap().contains("other machines"));
        assert!(refusal("192.168.1.20:8080", None).is_some());
        // A name is read too, and only one is known to be this computer.
        assert_eq!(refusal("localhost:8080", None), None);
        for name in ["my-laptop:8080", "app.example.com:80", "localhost.example.com:80", ""] {
            assert!(refusal(name, None).is_some_and(|why| why.contains("other machines")), "{name}");
        }
        assert!(refusal("127.0.0.1:8080", Some("https://app.example.com")).unwrap().contains("CORVID_PUBLIC_URL"));
    }

    /// With a data directory the users are in a file and survive a
    /// restart; the sentence said "memory only" in both cases.
    #[test]
    fn where_users_are_kept_is_said_for_a_file_and_for_memory() {
        let in_file = kept_where(Some(std::path::Path::new("/var/app/dev-sign-in.sqlite")));
        assert!(in_file.contains("kept in /var/app/dev-sign-in.sqlite and survive a restart"), "{in_file}");
        assert!(!in_file.contains("memory"), "{in_file}");
        let in_memory = kept_where(None);
        assert!(in_memory.contains("kept in memory only") && in_memory.contains("CORVID_SERVE_DATA_DIR"), "{in_memory}");
        assert!(!in_memory.contains("survive"), "{in_memory}");
    }

    #[test]
    fn a_host_is_this_computer_only_by_name_or_loopback_address() {
        for host in ["localhost", "localhost:8080", "LOCALHOST:1", "127.0.0.1", "127.0.0.1:8080", "[::1]", "[::1]:8080", "localhost:8080/path"] {
            assert!(is_this_computer(host), "{host}");
        }
        for host in ["", "example.com", "localhost.example.com", "127.0.0.1.example.com:80", "10.0.0.5:8080", "[2001:db8::1]:80", "evil.test:8080"] {
            assert!(!is_this_computer(host), "{host}");
        }
    }

    #[test]
    fn a_request_from_another_site_or_for_another_host_is_not_addressed_here() {
        assert!(addressed_here(Some("localhost:8080"), None));
        assert!(addressed_here(Some("127.0.0.1:8080"), Some("http://localhost:8080")));
        assert!(!addressed_here(None, None));
        assert!(!addressed_here(Some("rebound.example.com:8080"), None));
        assert!(!addressed_here(Some("localhost:8080"), Some("https://evil.example.com")));
        assert!(!addressed_here(Some("localhost:8080"), Some("null")));
    }
}
