use laravel::config::Section;
use laravel::http::NoContent;
use laravel::mail::{self, Message};
use laravel::prelude::*;
use serde_json::json;

use crate::config::auth::AdminAuth;
use crate::support::auth;

#[laravel::input]
#[validate(anyone)]
pub struct MagicRequest {
    #[validate(required, email)]
    pub email: String,
}

/// Which ways in are available right now. Public: the login screen needs it
/// before anyone has a token.
pub async fn options(config: Section<AdminAuth>) -> Json<serde_json::Value> {
    Json(json!({
        "token": true,
        "magic": config.magic_enabled() && !config.allowed_emails.is_empty(),
        "social": config.social_providers(),
        "muira": config.muira_configured(),
    }))
}

/// Always `204`, whether or not the address is allowed: the endpoint must not
/// answer "this email exists" to anyone who asks.
pub async fn request_magic(
    config: Section<AdminAuth>,
    Valid(form): Valid<MagicRequest>,
) -> laravel::Result<NoContent> {
    if !config.magic_enabled() || !config.allows(&form.email) {
        return Ok(NoContent);
    }

    let token = auth::create_magic_token(&form.email, config.magic_minutes).await?;
    let url = format!(
        "{}/v1/auth/magic/{token}",
        config.public_url.trim_end_matches('/')
    );
    let body = format!(
        "Seu link de acesso ao painel Pocket OTA:\n\n{url}\n\nEle vale por {} minutos e só pode ser usado uma vez.",
        config.magic_minutes
    );

    // The send is best effort from the caller's point of view: a broken mailer
    // must not turn into an account-enumeration oracle.
    if let Err(error) = mail::to(&form.email)
        .send(
            Message::new()
                .subject("Acesso ao painel Pocket OTA")
                .text(body),
        )
        .await
    {
        tracing::error!(%error, email = %form.email, "failed to send magic link");
    }

    Ok(NoContent)
}

pub async fn consume_magic(
    config: Section<AdminAuth>,
    Params(token): Params<String>,
) -> laravel::Result<Redirect> {
    let Some(email) = auth::consume_magic_token(&token).await? else {
        return Ok(Redirect::to(format!("{}#/acesso?erro=link", config.admin_url)));
    };

    let session = auth::create_session(&email, "magic", config.session_minutes).await?;

    Ok(Redirect::to(format!(
        "{}#/acesso?token={session}",
        config.admin_url
    )))
}

pub async fn me(request: Request) -> laravel::Result<Json<serde_json::Value>> {
    let presented = request.bearer_token().unwrap_or("");

    if let Some(session) = auth::resolve_session(presented).await? {
        return Ok(Json(json!({
            "mode": "session",
            "email": session.email,
            "provider": session.provider,
        })));
    }

    Ok(Json(json!({ "mode": "token", "email": null, "provider": null })))
}

pub async fn logout(request: Request) -> laravel::Result<NoContent> {
    let presented = request.bearer_token().unwrap_or("");
    auth::revoke_session(presented).await?;

    Ok(NoContent)
}
