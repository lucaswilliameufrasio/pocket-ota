use laravel::db;
use laravel::http::NoContent;
use laravel::prelude::*;
use serde_json::json;

use crate::models::{Adoption, AppEntry};

#[laravel::input]
#[validate(anyone)]
pub struct AdoptionPing {
    #[validate(required, one_of("ios", "android"))]
    pub platform: String,

    #[validate(required, regex(r"\A\d+\.\d+\.\d+\z"))]
    pub version: String,

    #[validate(required, min_value(0))]
    pub native: u32,
}

/// A launch counter, not a tracker.
///
/// There is no install id: the row is `app/platform/version/native/day` with a
/// hit count, so it answers "how many launches on 1.7.0 today" without keeping
/// anything that identifies a device. Unknown apps answer `204` on purpose:
/// telemetry is fire-and-forget, and a 404 would only teach a prober which
/// slugs exist.
pub async fn track(
    Params(app): Params<String>,
    Valid(ping): Valid<AdoptionPing>,
) -> laravel::Result<Response> {
    let Some(entry) = AppEntry::query().filter(AppEntry::slug.eq(&app)).first().await? else {
        return Ok(NoContent.into_response());
    };
    if !entry.platforms.has(&ping.platform) {
        return Ok(NoContent.into_response());
    }

    let day = laravel::time::today();

    db::table("adoptions")
        .upsert(
            db::values! {
                app: app,
                platform: ping.platform,
                version: ping.version,
                native: ping.native,
                day: day,
                hits: 1,
                created_at: laravel::now().timestamp(),
                updated_at: laravel::now().timestamp()
            },
            ["app", "platform", "version", "native", "day"],
            db::values! {
                hits: db::col("adoptions.hits") + db::excluded("hits"),
                updated_at: laravel::now().timestamp()
            },
        )
        .await?;

    Ok(NoContent.into_response())
}

/// Launch counts per version, grouped for the operator panel.
pub async fn show(Params(app): Params<String>) -> laravel::Result<Json<serde_json::Value>> {
    let rows = Adoption::query()
        .filter(Adoption::app.eq(&app))
        .order_by(Adoption::day.desc())
        .get()
        .await?;

    let mut totals: std::collections::BTreeMap<(String, String), u64> =
        std::collections::BTreeMap::new();
    let mut launches = 0;

    for row in &rows {
        *totals
            .entry((row.platform.clone(), row.version.clone()))
            .or_default() += row.hits;
        launches += row.hits;
    }

    let versions: Vec<_> = totals
        .into_iter()
        .map(|((platform, version), hits)| {
            json!({ "platform": platform, "version": version, "hits": hits })
        })
        .collect();

    Ok(Json(json!({ "data": { "launches": launches, "versions": versions } })))
}
