use laravel::config::Section;
use laravel::http::{Next, Request, Response, middleware};

use crate::config::ota::Ota;
use crate::support::auth;

/// Operator surface: every write and every listing requires the token.
///
/// Reads of the manifest and of the public key stay open; they are what devices
/// and operators need before they have a secret of their own.
#[middleware]
pub async fn require_admin(
    ota: Section<Ota>,
    request: Request,
    next: Next,
) -> laravel::Result<Response> {
    let presented = request.bearer_token().unwrap_or("");

    // The static token stays for CI and local scripts. A human session is the
    // bearer token issued by the login flows, stored hashed in the database.
    let static_ok = !ota.admin_token.is_empty()
        && constant_time_eq(presented.as_bytes(), ota.admin_token.as_bytes());

    if !static_ok && auth::resolve_session(presented).await?.is_none() {
        return Err(laravel::abort_with(401, "invalid bearer token"));
    }

    Ok(next.run(request).await)
}

fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    if left.is_empty() || left.len() != right.len() {
        return false;
    }

    left.iter()
        .zip(right.iter())
        .fold(0u8, |difference, (a, b)| difference | (a ^ b))
        == 0
}

#[cfg(test)]
mod tests {
    use super::constant_time_eq;

    #[test]
    fn tokens_must_match_exactly() {
        assert!(constant_time_eq(b"dev-admin-token", b"dev-admin-token"));
        assert!(!constant_time_eq(b"dev-admin-token", b"dev-admin-tokeN"));
        assert!(!constant_time_eq(b"dev-admin-token", b"dev-admin-tokens"));
        assert!(!constant_time_eq(b"", b""));
    }
}
