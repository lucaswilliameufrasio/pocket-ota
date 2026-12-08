use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use jsonwebtoken::jwk::{JwkSet, KeyAlgorithm};
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header};
use laravel::config::Section;
use laravel::http::client;
use laravel::prelude::*;
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::config::auth::AdminAuth;
use crate::support::auth;

#[derive(Deserialize)]
struct Discovery {
    issuer: String,
    authorization_endpoint: String,
    token_endpoint: String,
    jwks_uri: String,
}

#[derive(Deserialize)]
struct TokenResponse {
    id_token: Option<String>,
}

#[derive(Deserialize)]
struct Claims {
    #[allow(dead_code)]
    sub: String,
    email: Option<String>,
    #[serde(default)]
    email_verified: serde_json::Value,
    nonce: Option<String>,
}

#[laravel::query]
pub struct CallbackQuery {
    pub code: Option<String>,
    pub state: Option<String>,
    pub error: Option<String>,
}

/// Sends the operator to Muira with state, nonce and PKCE in the session.
pub async fn redirect(config: Section<AdminAuth>, session: Session) -> laravel::Result<Redirect> {
    if !config.muira_configured() {
        return Ok(denied(&config, "muira"));
    }

    let issuer = config
        .muira_issuer
        .as_deref()
        .unwrap_or_default()
        .trim_end_matches('/');

    let discovery: Discovery = client::get(format!(
        "{issuer}/.well-known/openid-configuration"
    ))
    .accept_json()
    .await?
    .json()?;

    let state = auth::random_token()?;
    let nonce = auth::random_token()?;
    let verifier = auth::random_token()?;
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));

    session.put("muira.state", &state);
    session.put("muira.nonce", &nonce);
    session.put("muira.verifier", &verifier);

    let redirect_uri = callback_url(&config);

    let url = format!(
        "{}?response_type=code&client_id={}&redirect_uri={}&scope={}&state={}&nonce={}&code_challenge={}&code_challenge_method=S256",
        discovery.authorization_endpoint,
        urlencoding::encode(config.muira_client_id.as_deref().unwrap_or_default()),
        urlencoding::encode(&redirect_uri),
        urlencoding::encode("openid email profile"),
        urlencoding::encode(&state),
        urlencoding::encode(&nonce),
        urlencoding::encode(&challenge),
    );

    Ok(Redirect::to(url))
}

pub async fn callback(
    config: Section<AdminAuth>,
    session: Session,
    Query(query): Query<CallbackQuery>,
) -> laravel::Result<Redirect> {
    let outcome = complete(&config, &session, query).await;

    match outcome {
        Ok(Some(email)) => {
            let session_token =
                auth::create_session(&email, "muira", config.session_minutes).await?;

            Ok(Redirect::to(format!(
                "{}#/acesso?token={session_token}",
                config.admin_url
            )))
        }
        Ok(None) => Ok(denied(&config, "acesso")),
        Err(error) => {
            tracing::warn!(%error, "muira callback failed");

            Ok(denied(&config, "muira"))
        }
    }
}

/// Returns the verified email when the whole exchange checks out.
async fn complete(
    config: &AdminAuth,
    session: &Session,
    query: CallbackQuery,
) -> laravel::Result<Option<String>> {
    if query.error.is_some() {
        return Ok(None);
    }

    let stored_state: Option<String> = session.pull("muira.state");
    let stored_nonce: Option<String> = session.pull("muira.nonce");
    let verifier: Option<String> = session.pull("muira.verifier");

    let (Some(code), Some(state), Some(expected_state), Some(expected_nonce), Some(verifier)) = (
        query.code,
        query.state,
        stored_state,
        stored_nonce,
        verifier,
    ) else {
        return Ok(None);
    };

    if state != expected_state {
        return Ok(None);
    }

    let issuer = config
        .muira_issuer
        .as_deref()
        .unwrap_or_default()
        .trim_end_matches('/');

    let discovery: Discovery = client::get(format!(
        "{issuer}/.well-known/openid-configuration"
    ))
    .accept_json()
    .await?
    .json()?;

    let client_id = config.muira_client_id.clone().unwrap_or_default();
    let client_secret = config.muira_client_secret.clone().unwrap_or_default();
    let redirect_uri = callback_url(config);

    let token: TokenResponse = client::post(&discovery.token_endpoint)
        .accept_json()
        .form([
            ("grant_type", "authorization_code"),
            ("code", code.as_str()),
            ("redirect_uri", redirect_uri.as_str()),
            ("client_id", client_id.as_str()),
            ("client_secret", client_secret.as_str()),
            ("code_verifier", verifier.as_str()),
        ])
        .await?
        .json()?;

    let Some(id_token) = token.id_token else {
        return Ok(None);
    };

    let claims = verify_id_token(&id_token, &discovery, &client_id, &expected_nonce).await?;
    let Some(email) = claims.email else {
        return Ok(None);
    };

    let verified = match &claims.email_verified {
        serde_json::Value::Bool(value) => *value,
        serde_json::Value::String(value) => value == "true",
        _ => false,
    };

    if !verified || !config.allows(&email) {
        return Ok(None);
    }

    Ok(Some(email))
}

async fn verify_id_token(
    id_token: &str,
    discovery: &Discovery,
    client_id: &str,
    expected_nonce: &str,
) -> laravel::Result<Claims> {
    let header = decode_header(id_token)?;
    let Some(kid) = header.kid else {
        return Err(laravel::Error::msg("id_token has no kid"));
    };

    let jwks: JwkSet = client::get(&discovery.jwks_uri)
        .accept_json()
        .await?
        .json()?;

    let Some(jwk) = jwks.find(&kid) else {
        return Err(laravel::Error::msg("unknown kid in the JWKS"));
    };

    // The JWKS may carry an ML-DSA (AKP) key first. Select by the key we know,
    // never by the token's header: a token cannot choose its own algorithm.
    if jwk.common.key_algorithm != Some(KeyAlgorithm::RS256) {
        return Err(laravel::Error::msg("unsupported id_token key"));
    }

    let mut validation = Validation::new(Algorithm::RS256);
    validation.set_audience(&[client_id]);
    validation.set_issuer(&[discovery.issuer.as_str()]);

    let data = decode::<Claims>(id_token, &DecodingKey::from_jwk(jwk)?, &validation)?;

    if data.claims.nonce.as_deref() != Some(expected_nonce) {
        return Err(laravel::Error::msg("id_token nonce mismatch"));
    }

    Ok(data.claims)
}

fn callback_url(config: &AdminAuth) -> String {
    config.muira_redirect_uri.clone().unwrap_or_else(|| {
        format!(
            "{}/auth/muira/callback",
            config.public_url.trim_end_matches('/')
        )
    })
}

fn denied(config: &AdminAuth, reason: &str) -> Redirect {
    Redirect::to(format!("{}#/acesso?erro={reason}", config.admin_url))
}
