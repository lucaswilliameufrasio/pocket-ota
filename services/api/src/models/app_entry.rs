use laravel::model::model;
use laravel::time::{Dates, Timestamp};
use serde::{Deserialize, Serialize};

/// The registry stores platforms and channels as JSON arrays. A newtype keeps
/// the model typed instead of falling back to an untyped JSON value.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, laravel::db::Json)]
pub struct StringList(pub Vec<String>);

impl StringList {
    pub fn has(&self, value: &str) -> bool {
        self.0.iter().any(|item| item == value)
    }
}

#[model(table = "apps")]
pub struct AppEntry {
    pub id: u64,
    pub slug: String,
    pub name: String,
    pub platforms: StringList,
    pub channels: StringList,
    pub created_by: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl AppEntry {
    pub fn allows(&self, platform: &str, channel: &str) -> bool {
        self.platforms.has(platform) && self.channels.has(channel)
    }
}

/// The contract documents camelCase fields and JSON columns as arrays, so the
/// admin surface is presented explicitly instead of serializing the model.
pub fn present_app(app: &AppEntry) -> serde_json::Value {
    serde_json::json!({
        "id": app.id,
        "slug": app.slug,
        "name": app.name,
        "platforms": app.platforms.0,
        "channels": app.channels.0,
        "createdBy": app.created_by,
        "createdAt": app.created_at.format("%Y-%m-%dT%H:%M:%SZ"),
    })
}
