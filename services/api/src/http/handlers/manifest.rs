use laravel::config::Section;
use laravel::http::NoContent;
use laravel::prelude::*;
use serde_json::json;

use crate::config::ota::Ota;
use crate::models::{AppEntry, Release, compare_versions};
use crate::support::signing::{ALGORITHM, Manifest, Signer};

#[laravel::query]
pub struct ManifestQuery {
    pub channel: Option<String>,
    pub native: Option<u32>,
    pub version: Option<String>,
}

/// The update a device should install, or `204` when it is already current.
///
/// The client sends its own native build so an update that expects a newer
/// binary is never offered: native code does not travel over the air.
pub async fn show(
    ota: Section<Ota>,
    Params((app, platform)): Params<(String, String)>,
    Query(query): Query<ManifestQuery>,
) -> laravel::Result<Response> {
    let channel = query.channel.unwrap_or_else(|| "stable".into());
    let native = query.native.unwrap_or(0);
    let current = query.version.unwrap_or_else(|| "0.0.0".into());

    // The registry is the contract: an unknown app or an undeclared
    // platform/channel answers 404/422 instead of an empty manifest that would
    // look like "you are up to date".
    let Some(entry) = AppEntry::query().filter(AppEntry::slug.eq(&app)).first().await? else {
        return Ok(Json(json!({ "message": format!("App {app} não cadastrado.") })).with_status(404));
    };
    if !entry.platforms.has(&platform) {
        return Ok(Json(json!({
            "message": format!("A plataforma {platform} não está cadastrada para {app}.")
        }))
        .with_status(404));
    }
    if !entry.channels.has(&channel) {
        return Ok(Json(json!({
            "message": format!("O canal {channel} não está cadastrado para {app}."),
            "channels": entry.channels.0,
        }))
        .with_status(422));
    }

    let candidates = Release::query()
        .filter(Release::app.eq(&app))
        .filter(Release::platform.eq(&platform))
        .filter(Release::channel.eq(&channel))
        .filter(Release::min_native.le(native))
        .get()
        .await?;

    let latest = candidates
        .into_iter()
        .max_by(|left, right| compare_versions(&left.version, &right.version));

    let Some(latest) = latest else {
        return Ok(NoContent.into_response());
    };
    if compare_versions(&latest.version, &current).is_le() {
        return Ok(NoContent.into_response());
    }

    // An unsigned manifest is not a degraded manifest, it is a broken
    // deployment: every client that pins a key would refuse it. Fail loudly
    // instead of letting devices quietly stop updating.
    let signer = match Signer::from_config(&ota.signing_key, &ota.signing_key_id) {
        Ok(Some(signer)) => signer,
        Ok(None) => {
            return Ok(Json(json!({
                "message": "Manifest signing is not configured: set OTA_SIGNING_KEY."
            }))
            .with_status(503));
        }
        Err(error) => {
            tracing::error!(%error, "OTA signing key is invalid");

            return Ok(Json(json!({
                "message": "Manifest signing key is invalid."
            }))
            .with_status(503));
        }
    };

    let notes = latest.notes.clone().unwrap_or_default();
    let published_at = latest.published_at_iso();
    let manifest = Manifest {
        app: &latest.app,
        platform: &latest.platform,
        channel: &latest.channel,
        version: &latest.version,
        sha256: &latest.sha256,
        size: latest.size,
        min_native: latest.min_native,
        mandatory: latest.mandatory,
        notes: &notes,
        published_at: &published_at,
    };
    let signature = signer.sign(&manifest.payload());

    Ok(Json(json!({
        "app": latest.app,
        "platform": latest.platform,
        "channel": latest.channel,
        "version": latest.version,
        "sha256": latest.sha256,
        "size": latest.size,
        "minNative": latest.min_native,
        "mandatory": latest.mandatory,
        "notes": notes,
        "publishedAt": published_at,
        "url": ota.artifact_url(&latest.sha256),
        "signature": {
            "alg": ALGORITHM,
            "kid": signer.kid(),
            "value": signature,
        },
    }))
    .into_response())
}

/// Public half of the signing key, so an operator can pin it in the app
/// without ever handling the secret.
pub async fn signing_key(ota: Section<Ota>) -> laravel::Result<Response> {
    let signer = match Signer::from_config(&ota.signing_key, &ota.signing_key_id) {
        Ok(Some(signer)) => signer,
        Ok(None) => {
            return Ok(
                Json(json!({ "message": "Manifest signing is not configured." })).with_status(503)
            );
        }
        Err(error) => {
            tracing::error!(%error, "OTA signing key is invalid");

            return Ok(
                Json(json!({ "message": "Manifest signing key is invalid." })).with_status(503)
            );
        }
    };

    Ok(Json(json!({
        "kid": signer.kid(),
        "alg": ALGORITHM,
        "publicKey": signer.public_key(),
    }))
    .into_response())
}
