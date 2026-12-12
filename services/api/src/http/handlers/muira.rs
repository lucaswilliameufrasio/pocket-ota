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

    let jwks = parse_jwks(client::get(&discovery.jwks_uri).accept_json().await?.json()?)?;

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

/// Muira publishes ML-DSA keys as `kty: "AKP"`, which `JwkSet` cannot
/// deserialize: one unknown key would fail the whole set. Keys we cannot use
/// are dropped first (RFC 7517 §5).
fn parse_jwks(mut document: serde_json::Value) -> laravel::Result<JwkSet> {
    if let Some(keys) = document.get_mut("keys").and_then(serde_json::Value::as_array_mut) {
        keys.retain(|key| {
            matches!(
                key.get("kty").and_then(serde_json::Value::as_str),
                Some("RSA" | "EC" | "oct" | "OKP")
            )
        });
    }

    Ok(serde_json::from_value(document)?)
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn rsa_key(kid: &str) -> serde_json::Value {
        json!({
            "kty": "RSA",
            "alg": "RS256",
            "use": "sig",
            "kid": kid,
            "n": "sXchDaQebHnPiGvyDOAT4saGEUetSyo9MKLOoWFsueri23bOdgWp4Dy1WlUzewbgBHod5pcM9H95GQRV3JDXboIRROSBigeC5yjU1hGzHHyXss8UDprecbAYxknTcQkhslANGRUZmdTOQ5qTRsLAt6BTYuyvVRdhS8exSZEy_c4gs_7svlJJQ4H9_NxsiIoLwAEk7-Q3UXERGYw_75IDrGA84-lA_-Ct4eTlXHBIY2EaV7t7LjJaynVJCpkv4LKjTTAumiGUIuQhrNhZLuF_RJLqHpM2kgWFLU7-VTdL1VbC2tejvcI2BlMkEpk1BzBZI0KQB0GaDWFLN-aEAw3vRw",
            "e": "AQAB"
        })
    }

    fn akp_key(kid: &str) -> serde_json::Value {
        json!({
            "kty": "AKP",
            "alg": "ML-DSA-44",
            "use": "sig",
            "kid": kid,
            "pub": "AAAA"
        })
    }

    #[test]
    fn unfiltered_akp_key_breaks_the_set() {
        let document = json!({ "keys": [akp_key("pq"), rsa_key("rsa")] });

        assert!(serde_json::from_value::<JwkSet>(document).is_err());
    }

    #[test]
    fn ignores_akp_keys_and_keeps_rsa() {
        let document = json!({ "keys": [akp_key("pq"), rsa_key("rsa"), akp_key("pq2")] });

        let jwks = parse_jwks(document).unwrap();

        assert_eq!(jwks.keys.len(), 1);
        let rsa = jwks.find("rsa").unwrap();
        assert_eq!(rsa.common.key_algorithm, Some(KeyAlgorithm::RS256));
        assert!(DecodingKey::from_jwk(rsa).is_ok());
        assert!(jwks.find("pq").is_none());
    }

    #[test]
    fn ignores_keys_without_kty() {
        let document = json!({ "keys": [{ "kid": "x" }, rsa_key("rsa")] });

        assert_eq!(parse_jwks(document).unwrap().keys.len(), 1);
    }

    #[test]
    fn rejects_document_without_keys() {
        assert!(parse_jwks(json!({ "other": [] })).is_err());
    }
}
