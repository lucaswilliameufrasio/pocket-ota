use laravel::config::Section;
use laravel::http::Created;
use laravel::model::create;
use laravel::prelude::*;
use serde_json::json;

use crate::config::ota::Ota;
use crate::models::{AppEntry, StringList, present_app};

#[laravel::input]
#[validate(anyone)]
pub struct NewApp {
    #[validate(required, max_length(64), regex(r"\A[a-z0-9-]+\z"), unique(AppEntry::slug))]
    pub slug: String,

    #[validate(required, max_length(80))]
    pub name: String,

    #[validate(required, min_items(1), each(one_of("ios", "android")))]
    pub platforms: Vec<String>,

    #[validate(required, min_items(1), each(max_length(32), regex(r"\A[a-z0-9-]+\z")))]
    pub channels: Vec<String>,
}

pub async fn index() -> laravel::Result<Json<serde_json::Value>> {
    let apps = AppEntry::query().order_by(AppEntry::slug).get().await?;
    let data: Vec<_> = apps.iter().map(present_app).collect();

    Ok(Json(json!({ "data": data })))
}

pub async fn store(
    ota: Section<Ota>,
    Valid(mut form): Valid<NewApp>,
) -> laravel::Result<Created<serde_json::Value>> {
    // Deduplicate without reordering: the operator's order is what the admin
    // panel shows, and the contract does not promise a sorted list.
    let mut seen = std::collections::HashSet::new();
    form.platforms.retain(|value| seen.insert(value.clone()));
    let mut seen = std::collections::HashSet::new();
    form.channels.retain(|value| seen.insert(value.clone()));

    let app = create!(AppEntry {
        slug: form.slug,
        name: form.name,
        platforms: StringList(form.platforms),
        channels: StringList(form.channels),
        created_by: Some(ota.operator.clone()),
    })
    .await?;

    Ok(Created(json!({ "data": present_app(&app) })))
}
