use laravel::config::Section;
use laravel::db;
use laravel::http::Created;
use laravel::http::client;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::validation::InvalidInput;
use serde_json::json;

use crate::config::ota::Ota;
use crate::models::{AppEntry, Release};

#[laravel::query]
pub struct ReleaseFilters {
    pub app: Option<String>,
    pub platform: Option<String>,
    pub channel: Option<String>,
}

#[laravel::input]
#[validate(anyone)]
#[serde(rename_all = "camelCase")]
pub struct NewRelease {
    #[validate(required, max_length(64), regex(r"\A[a-z0-9-]+\z"))]
    pub app: String,

    #[validate(required, one_of("ios", "android"))]
    pub platform: String,

    #[validate(max_length(32), regex(r"\A[a-z0-9-]+\z"))]
    pub channel: Option<String>,

    #[validate(required, regex(r"\A\d+\.\d+\.\d+\z"))]
    pub version: String,

    #[validate(min_value(0))]
    pub min_native: Option<u32>,

    #[validate(required, regex(r"\A[0-9a-f]{64}\z"))]
    pub sha256: String,

    #[validate(required, min_value(1))]
    pub size: u64,

    #[validate(max_length(500))]
    pub notes: Option<String>,

    pub mandatory: Option<bool>,
}

pub async fn index(
    ota: Section<Ota>,
    Query(filters): Query<ReleaseFilters>,
) -> laravel::Result<Json<serde_json::Value>> {
    let mut query = Release::query();

    if let Some(app) = filters.app {
        query = query.filter(Release::app.eq(app));
    }
    if let Some(platform) = filters.platform {
        query = query.filter(Release::platform.eq(platform));
    }
    if let Some(channel) = filters.channel {
        query = query.filter(Release::channel.eq(channel));
    }

    let releases = query
        .order_by(Release::published_at.desc())
        .limit(100)
        .get()
        .await?;
    let data: Vec<_> = releases
        .iter()
        .map(|release| release.present(&ota.artifacts_base))
        .collect();

    Ok(Json(json!({ "data": data })))
}

pub async fn store(
    ota: Section<Ota>,
    Valid(form): Valid<NewRelease>,
) -> laravel::Result<Response> {
    let channel = form.channel.clone().unwrap_or_else(|| "stable".into());

    let mut errors = InvalidInput::new();

    // Publishing only accepts apps the operator registered, so a typo can
    // never create a phantom app whose manifest no client would read.
    match AppEntry::query().filter(AppEntry::slug.eq(&form.app)).first().await? {
        None => {
            errors.add("app", "App não cadastrado. Cadastre o app antes de publicar uma release.");
        }
        Some(entry) => {
            if !entry.platforms.has(&form.platform) {
                errors.add(
                    "platform",
                    format!(
                        "A plataforma {} não está cadastrada para {}.",
                        form.platform, entry.slug
                    ),
                );
            }
            if !entry.channels.has(&channel) {
                errors.add(
                    "channel",
                    format!("O canal {channel} não está cadastrado para {}.", entry.slug),
                );
            }
        }
    }

    if !errors.is_empty() {
        return Err(errors.into());
    }

    // Publishing a release whose artifact was never uploaded would hand the
    // client a 502; check the artifact plane before accepting the row.
    let probe = format!(
        "{}/artifacts/{}",
        ota.probe_base().trim_end_matches('/'),
        form.sha256
    );
    let uploaded = client::head(&probe).await.map(|response| response.status().is_success());

    if !uploaded.unwrap_or(false) {
        return Ok(Json(json!({
            "message": "Artifact not found in the artifact service. Upload it first.",
            "sha256": form.sha256,
        }))
        .with_status(422));
    }

    let release = db::transaction(async |_tx| {
        let existing = Release::query()
            .filter(Release::app.eq(&form.app))
            .filter(Release::platform.eq(&form.platform))
            .filter(Release::channel.eq(&channel))
            .filter(Release::version.eq(&form.version))
            .first()
            .await?;

        let release = match existing {
            Some(mut release) => {
                update!(release {
                    min_native: form.min_native.unwrap_or(0),
                    sha256: form.sha256,
                    size: form.size,
                    notes: form.notes,
                    published_by: Some(ota.operator.clone()),
                    mandatory: form.mandatory.unwrap_or(false),
                    published_at: laravel::now(),
                })
                .await?;

                release
            }
            None => {
                create!(Release {
                    app: form.app,
                    platform: form.platform,
                    channel,
                    version: form.version,
                    min_native: form.min_native.unwrap_or(0),
                    sha256: form.sha256,
                    size: form.size,
                    mandatory: form.mandatory.unwrap_or(false),
                    notes: form.notes,
                    published_by: Some(ota.operator.clone()),
                    published_at: laravel::now(),
                })
                .await?
            }
        };

        db::table("published_versions")
            .insert_or_ignore(db::values! {
                app: release.app.clone(),
                platform: release.platform.clone(),
                version: release.version.clone(),
                created_at: laravel::now(),
                updated_at: laravel::now()
            })
            .await?;

        Ok(release)
    })
    .await?;

    Ok(Created(json!({ "data": release.present(&ota.artifacts_base) })).into_response())
}

pub async fn destroy(Params(id): Params<u64>) -> laravel::Result<Json<serde_json::Value>> {
    let release = Release::find(id).await?.or_abort(404)?;
    release.delete().await?;

    Ok(Json(json!({ "deleted": id })))
}
