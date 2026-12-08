use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use laravel::db;
use laravel::model::create;
use laravel::prelude::*;
use sha2::{Digest, Sha256};

use crate::models::{AdminSession, LoginToken};

/// 32 random bytes, URL-safe. The caller sees it once; only the hash is stored.
pub fn random_token() -> laravel::Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|error| laravel::Error::msg(error.to_string()))?;

    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

pub fn hash_token(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

pub async fn create_session(
    email: &str,
    provider: &str,
    minutes: i64,
) -> laravel::Result<String> {
    let token = random_token()?;
    let now = laravel::now();

    create!(AdminSession {
        token_hash: hash_token(&token),
        email: email.to_owned(),
        provider: provider.to_owned(),
        expires_at: now.timestamp() + minutes.minutes(),
        created_at: now.timestamp(),
    })
    .await?;

    Ok(token)
}

pub async fn resolve_session(token: &str) -> laravel::Result<Option<AdminSession>> {
    if token.is_empty() {
        return Ok(None);
    }

    AdminSession::query()
        .filter(AdminSession::token_hash.eq(hash_token(token)))
        .filter(AdminSession::expires_at.gt(laravel::now().timestamp()))
        .first()
        .await
}

pub async fn revoke_session(token: &str) -> laravel::Result<()> {
    if token.is_empty() {
        return Ok(());
    }

    db::table("admin_sessions")
        .filter(db::col("token_hash").eq(hash_token(token)))
        .delete()
        .await?;

    Ok(())
}

pub async fn create_magic_token(email: &str, minutes: i64) -> laravel::Result<String> {
    let token = random_token()?;
    let now = laravel::now();

    create!(LoginToken {
        token_hash: hash_token(&token),
        email: email.to_owned(),
        expires_at: now.timestamp() + minutes.minutes(),
        used_at: None,
        created_at: now.timestamp(),
    })
    .await?;

    Ok(token)
}

/// Consume once: the conditional update is what makes a double click harmless.
pub async fn consume_magic_token(token: &str) -> laravel::Result<Option<String>> {
    let hash = hash_token(token);
    let now = laravel::now().timestamp();

    let claimed = db::table("login_tokens")
        .filter(db::col("token_hash").eq(hash.as_str()))
        .filter(db::col("used_at").is_null())
        .filter(db::col("expires_at").gt(now))
        .update(db::values! { used_at: now })
        .await?;

    if claimed == 0 {
        return Ok(None);
    }

    let token = LoginToken::query()
        .filter(LoginToken::token_hash.eq(hash))
        .first()
        .await?;

    Ok(token.map(|token| token.email))
}

#[cfg(test)]
mod tests {
    use super::{hash_token, random_token};

    #[test]
    fn tokens_are_unique_and_hash_to_64_hex() {
        let one = random_token().unwrap();
        let two = random_token().unwrap();

        assert_ne!(one, two);
        assert_eq!(hash_token(&one).len(), 64);
        assert!(hash_token(&one).chars().all(|c| c.is_ascii_hexdigit()));
    }
}
