use laravel::auth::social::{self, Provider};
use laravel::config::Section;
use laravel::prelude::*;

use crate::config::auth::AdminAuth;
use crate::support::auth;

pub async fn redirect(Params(provider): Params<Provider>) -> laravel::Result<Redirect> {
    social::redirect(provider)
}

/// The provider proves the email; the allowlist decides who may operate.
/// Accounts are not stored: the operator identity lives in the session row.
pub async fn callback(
    Params(provider): Params<Provider>,
    config: Section<AdminAuth>,
) -> laravel::Result<Redirect> {
    let profile = social::user(provider).await?;

    let Some(email) = profile.verified_email() else {
        return Ok(denied(&config, "email"));
    };
    if !config.allows(email) {
        return Ok(denied(&config, "acesso"));
    }

    let session = auth::create_session(
        email,
        profile.provider.as_str(),
        config.session_minutes,
    )
    .await?;

    Ok(Redirect::to(format!(
        "{}#/acesso?token={session}",
        config.admin_url
    )))
}

fn denied(config: &AdminAuth, reason: &str) -> Redirect {
    Redirect::to(format!("{}#/acesso?erro={reason}", config.admin_url))
}
